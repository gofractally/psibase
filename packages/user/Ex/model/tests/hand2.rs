//! Stage 2 (2a to 2d, 2f): figures worked out by hand against what the MODEL
//! answers now. Every number is typed (the arithmetic is in the comment
//! beside it), none is read from an `expect`. Where a planted fault bends
//! the figure, the same test shows the typed figure NO LONGER comes out:
//! the test is not one that passes whatever the model does.

mod common;
use common::{expect, file, num, refused, result, run, state, t, transfers};
use ex_model::check::check_invariants;
use ex_model::fault::{Fault, Faults};
use ex_model::model::{Action, Answer};
use ex_model::{vector, Model, Ratio};

/// The model after the first `steps` steps of a vector, under planted
/// faults (no invariant is checked: a fault breaks them).
fn at(name: &str, steps: usize, faults: Faults) -> Model {
    let v = file(name);
    let mut m = vector::setup(&v).unwrap();
    m.faults = faults;
    for step in v["steps"].as_array().unwrap().iter().take(steps) {
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        if let Ok((next, _)) = m.step(
            step["time"].as_u64().unwrap() as u32,
            step["sender"].as_str().unwrap(),
            &act,
        ) {
            m = next;
        }
    }
    m
}

const ANY_BUY: Ratio = Ratio {
    quote: u64::MAX,
    base: 1,
};
const ANY_SELL: Ratio = Ratio {
    quote: 1,
    base: u64::MAX,
};

/// 4n where a share is not a whole number of atoms (`exit-net-entry-rounded`): THE KEPT
/// PRODUCT AT A BUY-OUT. The pool before carol: 98,765,433 base, 10,124,999,908 quote,
/// 100,000,000 shares. Her 1,012,499 shares cost, rounded up,
/// ceil(98,765,433 * 1,012,499 / 10^8) = ceil(999,999.02) = 1,000,000 base (one more share
/// would cost 1,000,001) and ceil(10,124,999,908 * 1,012,499 / 10^8) = 102,515,523 quote:
/// the pool with her money in is 99,765,433 and 10,227,515,431 on 101,012,499 shares. The
/// slice that buys alice out retires as many shares and puts aside, rounded down,
/// floor(99,765,433 * 1,012,499 / 101,012,499) = 999,999 base and
/// floor(10,227,515,431 * 1,012,499 / 101,012,499) = 102,515,522 quote. One atom of each
/// stays; the share count is what it was; the product is set again from the reserves.
/// The step check passes it: `state` checks every step (until 20 Dec the check called a
/// product that moved with the share count unchanged "moved in a trade").
#[test]
fn a_buy_out_sets_the_product_again() {
    let pool = |steps, faults| {
        let m = at("exit-net-entry-rounded", steps, faults);
        let p = &m.markets[&1];
        (p.x, p.y, p.t, p.k)
    };
    // Before her the product is the one set at creation: bob's take did not move it.
    assert_eq!(
        pool(3, Faults::NONE),
        (
            98_765_433,
            10_124_999_908,
            100_000_000,
            100_000_000 * 10_000_000_000
        )
    );
    assert_eq!(
        pool(4, Faults::NONE),
        (
            98_765_434,
            10_124_999_909,
            100_000_000,
            98_765_434 * 10_124_999_909
        )
    );
    let checked = state("exit-net-entry-rounded", 4);
    assert_eq!(checked.markets[&1].k, 98_765_434 * 10_124_999_909);
    // Planted: the slice leaves the product as the entry set it, with her money in.
    assert_eq!(
        pool(4, Faults::one(Fault::ProductNotSetAtExit)),
        (
            98_765_434,
            10_124_999_909,
            100_000_000,
            99_765_433 * 10_227_515_431
        )
    );
}

/// actions-2.md section 7, rule 18s: T = 100,000,000 shares, 600 s,
/// qcarry = 0: num = 50,000 * 100,000,000 * 600 = 3 * 10^15;
/// 3 * 10^15 / (86,400 * 10^6) = 34,722 and 19,200,000,000 over.
#[test]
fn the_pinned_exit_slice() {
    assert_eq!(50_000u128 * 100_000_000 * 600, 3_000_000_000_000_000);
    assert_eq!(
        3_000_000_000_000_000u128 - 34_722 * 86_400_000_000,
        19_200_000_000
    );
    let pin = |faults| {
        let m = at("exit-queue-pin", 4, faults);
        let q = &m.s2.markets[&1].queue;
        (q.retired, q.qcarry, q.paid_at)
    };
    assert_eq!(pin(Faults::NONE), (34_722, 19_200_000_000, 1601));
    assert_ne!(
        pin(Faults::one(Fault::ExitNoCarry)),
        (34_722, 19_200_000_000, 1601)
    );

    let m = state("exit-queue-pin", 4);
    let (pool, gen) = (&m.markets[&1], &m.s2.markets[&1].queue.gens[&1]);
    // Both reserves fall by 34,722 / 100,000,000: 34,722 base, 3,472,200 quote. The price stays 100.
    assert_eq!(
        (pool.x, pool.y, pool.t),
        (99_965_278, 9_996_527_800, 99_965_278)
    );
    // QS = 50,000,000 * 2^32 = 214,748,364,800,000,000 units. qacc counts 2^-160 of an atom a unit:
    // floor(34,722 * 2^160 / QS) = floor(34,722 * 2^128 / 50,000,000), and
    // 163,961,372,957,212,672 of the division is carried (`qrem`); for the quote,
    // floor(3,472,200 * 2^128 / 50,000,000) and 75,261,570,921,267,200.
    assert_eq!(
        (gen.qr, gen.qs, gen.due),
        (49_965_278, 50_000_000u128 << 32, [34_722, 3_472_200])
    );
    assert_eq!(
        gen.acc.map(|a| a.to_string()),
        [
            "236305686884576506567505862384917116",
            "23630568688457650656750586238491711676"
        ]
    );
    assert_eq!(
        gen.rem.map(|r| r.to_string()),
        ["163961372957212672", "75261570921267200"]
    );
    // Alice may claim floor(stake * qacc / 2^160): her stake is all of QS, so it is what was put
    // aside less the remainder, which is under 2^-48 of an atom: 34,721 and 3,472,199 for now.
    assert_eq!(
        m.s2.exit_figures("alice", 1),
        Some((49_965_278, [34_721, 3_472_199]))
    );
    // The supply still counts the retired shares; the queue's row holds waiting + retired.
    assert_eq!(
        m.ledger
            .balance(&ex_model::Address::queue(1), pool.share_token),
        50_000_000
    );

    // One second later: 50,000 * 99,965,278 + 19,200,000,000 = 5,017,463,900,000:
    // 58 shares and 6,263,900,000 over.
    assert_eq!(
        50_000u128 * 99_965_278 + 19_200_000_000 - 58 * 86_400_000_000,
        6_263_900_000
    );
    let m = state("exit-queue-pin", 5);
    let q = &m.s2.markets[&1].queue;
    assert_eq!(
        (q.retired, q.qcarry, q.paid_at),
        (34_780, 6_263_900_000, 1602)
    );
    // A second action in that block: the clock step runs once.
    assert_eq!(state("exit-queue-pin", 6).s2.markets[&1].queue, *q);
}

/// [model rep:L37]: a pool of 1,000,000 shares pays 0.5787 of a share a
/// second. By hand, with den = 86,400,000,000 and num = 50,000 * T + carry:
/// 5.0e10 (0), 1.0e11 (1, T = 999,999), 6.359995e10 (0), 1.135999e11 (1),
/// 7.71998e10 (0), 1.271997e11 (1), 9.079955e10 (1), 5.439935e10 (0),
/// 1.0439915e11 (1), 6.79989e10 (0), 1.1799865e11 (1), 8.159835e10 (0).
#[test]
fn a_small_pool_is_paid_by_the_carried_fraction() {
    let retired = |faults| {
        (0..12)
            .map(|i| {
                at("exit-queue-small-pool", 3 + i, faults).s2.markets[&1]
                    .queue
                    .retired
            })
            .collect::<Vec<u64>>()
    };
    assert_eq!(retired(Faults::NONE), [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6]);
    // Whole shares only: never paid.
    assert_eq!(retired(Faults::one(Fault::ExitNoCarry)), [0; 12]);
    assert_eq!(
        state("exit-queue-small-pool", 14).s2.markets[&1]
            .queue
            .qcarry,
        81_598_350_000
    );
}

/// 600 slices of 1 s against one of 600 s, each worked here by the rule
/// itself: the carry loses no fraction; the 6 shares between them are the
/// rule's (each slice is of the shares the pool has THEN).
#[test]
fn six_hundred_slices_of_a_second() {
    let (mut shares, mut carry, mut gone) = (100_000_000u128, 0u128, 0u128);
    for _ in 0..600 {
        let num = 50_000 * shares + carry;
        (carry, shares, gone) = (
            num % 86_400_000_000,
            shares - num / 86_400_000_000,
            gone + num / 86_400_000_000,
        );
    }
    assert_eq!(gone, 34_716);
    let m = state("exit-queue-steps-equal", 605);
    assert_eq!(
        (
            m.s2.markets[&1].queue.retired,
            m.s2.markets[&2].queue.retired
        ),
        (34_716, 34_722)
    );
    assert_eq!(m.s2.markets[&1].queue.qcarry as u128, carry);
    // A day's gap pays 600 seconds' worth, no more.
    let gap = |faults| {
        at("exit-queue-gap-cap", 3, faults).s2.markets[&1]
            .queue
            .retired
    };
    assert_eq!(gap(Faults::NONE), 34_722);
    // 50,000 ppm of 100,000,000 shares for the whole day.
    assert_eq!(gap(Faults::one(Fault::SliceIgnoresGapCap)), 5_000_000);
}

/// 9b at the atom, the arithmetic done here on the pool's own figures. The
/// usual pool (10^9, 10^11) at its average has the reference reserves
/// (999,999,999, 99,999,999,995) (tests/clock.rs). A buy leaves
/// Y' = ceil(10^20 / X'); the largest buy inside 2.5% (the default band) is 12,270,403 base.
#[test]
fn a_pool_leg_ends_at_the_band_to_the_atom() {
    const RB: u128 = 999_999_999;
    const RQ: u128 = 99_999_999_995;
    let k = 100_000_000_000_000_000_000u128;
    let buy_inside = |x: u128, y: u128| y * RB * 1_000_000 <= x * RQ * 1_025_000;
    let sell_inside = |x: u128, y: u128| y * RB * 1_000_000 >= x * RQ * 975_000;
    let after = |x: u128| (x, k.div_ceil(x));
    let (x, y) = after(1_000_000_000 - 12_270_403);
    assert_eq!((x, y), (987_729_597, 101_242_283_621));
    assert!(buy_inside(x, y) && !buy_inside(after(x - 1).0, after(x - 1).1));
    let (sx, sy) = after(1_000_000_000 + 12_739_366);
    assert_eq!((sx, sy), (1_012_739_366, 98_742_088_397));
    assert!(sell_inside(sx, sy) && !sell_inside(after(sx + 1).0, after(sx + 1).1));

    let v = run("band-edge");
    // Exactly to the band: the whole amount, nothing stopped.
    assert_eq!(
        [num(&result(&v, 4)["base"]), num(&result(&v, 4)["stopped"])],
        [12_270_403, 0]
    );
    assert_eq!(
        [num(&result(&v, 8)["base"]), num(&result(&v, 8)["stopped"])],
        [12_739_366, 0]
    );
    // One atom more: the atom stays with the taker and the result says why.
    assert_eq!(
        [num(&result(&v, 5)["base"]), num(&result(&v, 5)["stopped"])],
        [12_270_403, 3]
    );
    assert_eq!(
        [num(&result(&v, 9)["base"]), num(&result(&v, 9)["stopped"])],
        [12_739_366, 3]
    );
    // At the band the pool trades nothing more that way, and trades back.
    assert_eq!(refused(&v, 6), "nothing done");
    assert_eq!(refused(&v, 10), "nothing done");
    assert_eq!(num(&result(&v, 11)["base"]), 1000);
    let m = state("band-edge", 12);
    assert_eq!((m.markets[&1].x as u128, m.markets[&1].y as u128), (x, y));
    assert_eq!((m.markets[&3].x as u128, m.markets[&3].y as u128), (sx, sy));
    // Measured from the pool's own price instead of the average the same
    // take would go on: after it the pool IS the reference.
    let m = at("band-edge", 5, Faults::one(Fault::RefFromPool));
    assert_ne!(
        m.step(
            1001,
            "bob",
            &Action::Take {
                market: 1,
                mode: 0,
                side: 0,
                amount: 1,
                worst_price: ANY_BUY,
                at_least: 0
            }
        )
        .map(|_| ()),
        Err("nothing done".into())
    );
}

/// 9b's second bound, `R[t] - floor[t] >= SD[t]` (19 Dec, the coordinator's ruling on the
/// stream's finding, shape (a); before: `R[t] >= SD[t]`): the debt is SET here.
/// With 1,000,000 base of the pool's 1,000,000,000 not lent and a base floor of 10,000, a
/// buy of 5,000,000 gets 990,000 and the result says 3: the pool keeps its floor ABOVE what
/// is lent. And so for quote (floor 2,048). (The takes are in the block of the state set, so
/// no interest is charged on it.)
/// PLANTED (LegReadsWholeReserve, the reading before): the buy gets the whole 1,000,000.
#[test]
fn a_pool_leg_never_pays_out_what_is_lent() {
    let mut m = state("clock-average", 1);
    m.s2.markets.get_mut(&1).unwrap().debt[0].sd = 999_000_000;
    m.s2.markets.get_mut(&1).unwrap().debt[1].sd = 99_990_000_000;
    let buy = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 5_000_000,
        worst_price: ANY_BUY,
        at_least: 0,
    };
    let (next, out) = m.step(1000, "bob", &buy).unwrap();
    let Answer::Take(r) = &out.result else {
        panic!("a take")
    };
    assert_eq!(
        (r.base, next.markets[&1].x, out.more.take.map(|t| t.stopped)),
        (990_000, 999_010_000, Some(3))
    );
    let mut before = m.clone();
    before.faults = Faults::one(Fault::LegReadsWholeReserve);
    let (next, _) = before.step(1000, "bob", &buy).unwrap();
    assert_eq!(next.markets[&1].x, 999_000_000);
    // A sell pays out quote: 10,000,000 of it is not lent, 2,048 of that its floor.
    let sell = Action::Take {
        market: 1,
        mode: 0,
        side: 1,
        amount: 5_000_000,
        worst_price: ANY_SELL,
        at_least: 0,
    };
    let (next, out) = m.step(1000, "bob", &sell).unwrap();
    assert!(
        next.markets[&1].y >= 99_990_002_048 && next.markets[&1].y < 99_990_002_048 + 200,
        "{}",
        next.markets[&1].y
    );
    assert_eq!(out.more.take.map(|t| t.stopped), Some(3));
    // Planted: the leg ignores what is lent; the step check reports it.
    m.faults = Faults::one(Fault::LegIgnoresLent);
    let (next, out) = m.step(1000, "bob", &buy).unwrap();
    assert_eq!(next.markets[&1].x, 995_000_000);
    let trouble = check_invariants(&m, "bob", &buy, &next, &out).unwrap_err();
    assert!(trouble.contains("paid out what is lent"), "{trouble}");
}

/// S2: the guard refuses a debit of another's margin row; without the
/// guard the step check reports it.
#[test]
fn the_margin_guard_and_its_check() {
    // Bob and carol hold margin rows of market 1; bob takes in SPOT mode.
    let mut m = state("wall-every-action", 5);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 700_000,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 0,
    };
    let (next, out) = m.step(1005, "bob", &take).expect("the take");
    check_invariants(&m, "bob", &take, &next, &out).unwrap();
    m.faults = Faults::one(Fault::MakerMarginDebit);
    assert_eq!(m.step(1005, "bob", &take).unwrap_err(), "fault: margin");
    m.faults = m.faults.with(Fault::GuardS2Removed);
    let (next, out) = m.step(1005, "bob", &take).expect("no guard");
    let trouble = check_invariants(&m, "bob", &take, &next, &out).unwrap_err();
    assert!(trouble.starts_with("S2: ex.carol.17.1"), "{trouble}");
}

/// 2a, typed: the pinned pool leg of stage 1 (624,414 base for 62,480,414
/// and 62,481 of fee) paid FROM and delivered INTO the margin row, and the
/// position counted from the row: 200,000,000 - 62,542,895 = 137,457,105.
#[test]
fn a_margin_take_stays_in_the_margin_account() {
    let v = run("m-take-from-margin");
    assert_eq!(
        transfers(&v, 2),
        vec![
            t("ex.bob.17.1", "ex.ex.18.1", 2, "62542895"),
            t("ex.ex.18.1", "ex.bob.17.1", 1, "624414")
        ]
    );
    let m = state("m-take-from-margin", 3);
    assert_eq!(
        m.s2.positions[&("bob".to_string(), 1)].held,
        [624_414, 137_457_105]
    );
    // A level too: 1,000 at 100.25 costs 100,250, paid to the level's proceeds from MARGIN.
    assert_eq!(
        transfers(&v, 4)[..2],
        [
            t("ex.ex.19.4315743010", "ex.bob.17.1", 1, "1000"),
            t("ex.bob.17.1", "ex.ex.22.1", 2, "100250")
        ]
    );
    // Planted: the delivery goes to SPOT; the wall's check reports it.
    let mut m = state("m-take-from-margin", 2);
    m.faults = Faults::one(Fault::MarginDeliveryToSpot);
    let take = Action::Take {
        market: 1,
        mode: 1,
        side: 0,
        amount: 1_000_000,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 0,
    };
    let (next, out) = m.step(1002, "bob", &take).unwrap();
    assert!(check_invariants(&m, "bob", &take, &next, &out)
        .unwrap_err()
        .starts_with("I10"));
}

/// M1 and rule 23, typed: 300 from the owner's wallet and 200 from a
/// stranger's are in the row and not in `held` until an action of the
/// owner counts them, once: 500. A stranger's `credit` counts nothing of
/// bob's: 50 more wait until bob moves, then 550 can leave and 551 cannot.
#[test]
fn deposits_are_counted_by_reading_the_row() {
    let held = |steps| {
        state("m-credit-deposits", steps)
            .s2
            .positions
            .get(&("bob".to_string(), 1))
            .map_or([0, 0], |p| p.held)
    };
    let row = |steps| {
        state("m-credit-deposits", steps)
            .ledger
            .balance(&ex_model::Address::margin("bob", 1), 1)
    };
    assert_eq!((held(7), row(7)), ([0, 0], 500));
    assert_eq!((held(8), row(8)), ([500, 0], 500));
    assert_eq!((held(9), row(9)), ([500, 0], 500));
    assert_eq!((held(11), row(11)), ([500, 0], 550));
    let v = run("m-credit-deposits");
    assert_eq!(refused(&v, 11), "insufficient funds");
    assert_eq!(
        transfers(&v, 12),
        vec![t("ex.bob.17.1", "ex.bob.16.0", 1, "550")]
    );
    // Planted: `held` not lowered by the move out: it stays at what the row
    // no longer holds.
    let m = at("m-credit-deposits", 13, Faults::one(Fault::MoveKeepsHeld));
    assert_ne!(
        m.s2.positions
            .get(&("bob".to_string(), 1))
            .map_or([0, 0], |p| p.held),
        [0, 0]
    );
}

/// 18b's rounding, typed. One slice retires 7 + 11 + 13 = 31 shares of
/// 103,000,000 from a pool of 102,000,000 base and 10,400,980,393 quote:
/// floor(102,000,000 * 31 / 103,000,000) = 30 and
/// floor(10,400,980,393 * 31 / 103,000,000) = 3,130 are put aside. The rows
/// get 6 + 10 + 12 = 28 and 706 + 1,110 + 1,312 = 3,128: 2 and 2 are left,
/// and go to the fee pot with the generation's last row.
#[test]
fn the_dust_of_a_closed_queue_generation_goes_to_the_pot() {
    let v = run("exit-claim-dust");
    let paid = |step| {
        transfers(&v, step)[..2]
            .iter()
            .map(|x| x.3.parse::<u64>().unwrap())
            .collect::<Vec<u64>>()
    };
    assert_eq!(
        [paid(8), paid(9), paid(10)],
        [vec![6, 706], vec![10, 1110], vec![12, 1312]]
    );
    let pot = |steps, faults| {
        let m = at("exit-claim-dust", steps, faults);
        (
            m.markets[&1].fx,
            m.markets[&1].fy,
            m.s2.markets[&1].debt[0].exit_due,
            m.s2.markets[&1].debt[1].exit_due,
        )
    };
    assert_eq!(pot(8, Faults::NONE), (0, 100_981, 0, 0));
    assert_eq!(
        pot(10, Faults::NONE),
        (0, 100_981, 30 - 6 - 10, 3130 - 706 - 1110)
    );
    assert_eq!(pot(11, Faults::NONE), (2, 100_983, 0, 0));
    // Planted: the last row does not sweep: 2 and 2 stay owed to nobody.
    assert_eq!(
        pot(11, Faults::one(Fault::ExitDustKept)),
        (0, 100_981, 2, 2)
    );
}

/// 4n, typed: an entry of 1,000,000 shares' worth beside 50,000,000
/// waiting retires 1,000,000 of them at once: the pool's figures do not
/// move (what the entrant paid in is put aside for the leavers), the
/// supply grows by the entrant's shares and is `T + RETIRED`.
#[test]
fn an_entry_pays_those_waiting_first() {
    let figures = |steps, faults| {
        let m = at("exit-net-entry", steps, faults);
        let (p, m2) = (&m.markets[&1], &m.s2.markets[&1]);
        (
            p.x,
            p.y,
            p.t,
            m2.queue.retired,
            m2.debt[0].exit_due,
            m.ledger.tokens[&p.share_token].supply,
        )
    };
    assert_eq!(
        figures(2, Faults::NONE),
        (100_000_000, 10_000_000_000, 100_000_000, 0, 0, 100_000_000)
    );
    assert_eq!(
        figures(3, Faults::NONE),
        (
            100_000_000,
            10_000_000_000,
            100_000_000,
            1_000_000,
            1_000_000,
            101_000_000
        )
    );
    // 60,000,000 more: 49,000,000 net, 11,000,000 are new shares of the pool.
    assert_eq!(
        figures(4, Faults::NONE),
        (
            111_000_000,
            11_100_000_000,
            111_000_000,
            50_000_000,
            50_000_000,
            161_000_000
        )
    );
    assert_ne!(
        figures(3, Faults::one(Fault::EntrantMintedTwice)),
        figures(3, Faults::NONE)
    );
    // Alice is paid 50,000,000 and 5,000,000,000 and her 50,000,000 shares are burnt. Her stake is
    // all 50,000,000 * 2^32 units: the first entry's 1,000,000 base are 2^128 / 50 steps of `qacc`
    // a unit, which is no whole number; what that division left is carried, and with the second
    // entry's 49,000,000 the two make 2^128 steps exactly. Nothing is left for the pot.
    let v = run("exit-net-entry");
    assert_eq!(
        transfers(&v, 4),
        vec![
            t("ex.ex.18.1", "ex.alice.16.0", 1, "50000000"),
            t("ex.ex.18.1", "ex.alice.16.0", 2, "5000000000"),
            t("ex.ex.21.1", "ex.ex.0.0", 3, "50000000")
        ]
    );
    // Planted: what a slice's division leaves is dropped, and she is an atom short.
    assert_eq!(
        at(
            "exit-net-entry",
            4,
            Faults::one(Fault::ExitRemainderDropped)
        )
        .s2
        .exit_figures("alice", 1),
        Some((0, [49_999_999, 5_000_000_000]))
    );
    assert_eq!(
        figures(5, Faults::NONE),
        (111_000_000, 11_100_000_000, 111_000_000, 0, 0, 111_000_000)
    );
}

/// Rule 18 as repaired (A2 2026-12-18, run 2). The set-up that package
/// A2 reported against the first text: a generation netted down to ONE
/// waiting share, then a joiner. `QS` = 10,000,000 * 2^32 stands for one
/// share when bob joins with 2,000,000: his stake is 2,000,000 * 10,000,000
/// * 2^32 units, 2,000,000 of every 2,000,001. Twenty slices of a minute
/// retire 70,809 shares and put aside 70,809 base and 7,080,900 quote (the
/// pool holds one base and a hundred quote a share). His part:
/// 70,809 * 2,000,000 / 2,000,001 = 70,808.96 and 7,080,896.46.
#[test]
fn a_late_joiner_is_paid_his_part() {
    let m = state("exit-queue-late-joiner", 6);
    let bob = &m.s2.exits[&("bob".to_string(), 1)];
    assert_eq!(bob.stake, 2_000_000u128 * 10_000_000 * (1u128 << 32));
    let m = state("exit-queue-late-joiner", 26);
    assert_eq!(m.s2.markets[&1].queue.retired, 70_809);
    assert_eq!(
        m.s2.exit_figures("bob", 1),
        Some((1_929_191, [70_808, 7_080_896]))
    );
    // Planted: the accumulator of the first text (64 fraction bits). One step of it is worth
    // stake / 2^64 = 4,656.6 atoms to bob; a slice's 3,541 base is no step, its 354,100 quote 76:
    // NO base at all, and 7,064,081 quote. That is the fault that was reported.
    let narrow = at(
        "exit-queue-late-joiner",
        26,
        Faults::one(Fault::ExitAccNarrow),
    );
    assert_eq!(
        narrow.s2.exit_figures("bob", 1),
        Some((1_929_191, [0, 7_064_081]))
    );
    // What reaches the fee pot when the generation's last row goes is the atom each of the two
    // floors of alice's row left, per token: 10,070,808 base were put aside for the generation
    // (9,999,999 by her own entry, 70,809 by the slices) and 9,999,998 + 70,808 + 1 paid.
    let m = state("exit-queue-late-joiner", 29);
    assert_eq!((m.markets[&1].fx, m.markets[&1].fy), (1, 1));
    let v = run("exit-queue-late-joiner");
    assert_eq!(
        transfers(&v, 26)[..2],
        [
            t("ex.ex.18.1", "ex.bob.16.0", 1, "70808"),
            t("ex.ex.18.1", "ex.bob.16.0", 2, "7080896")
        ]
    );
}

/// The milder, honest form: a joiner in the last hundredth of a percent of
/// a generation, with a slice every second. 1,000 of alice's shares wait
/// when bob joins with 2,000,000: 2,000 of every 2,001 units are his.
/// Twenty slices retire 1,062 shares: 1,062 base and 106,200 quote.
/// 1,062 * 2,000 / 2,001 = 1,061.47; 106,200 * 2,000 / 2,001 = 106,146.9.
#[test]
fn a_joiner_at_the_end_of_a_generation_is_paid_his_part() {
    let m = state("exit-queue-last-joiner", 4);
    let gen = &m.s2.markets[&1].queue.gens[&1];
    assert_eq!((gen.qr, gen.qs), (1_000, 10_201_000u128 << 32));
    let m = state("exit-queue-last-joiner", 25);
    let (q, bob) = (
        &m.s2.markets[&1].queue,
        &m.s2.exits[&("bob".to_string(), 1)],
    );
    assert_eq!((q.retired - 10_200_000, q.qg, bob.g), (1_062, 1, 1));
    assert_eq!(bob.stake * 2_001, q.gens[&1].qs * 2_000);
    assert_eq!(m.s2.exit_figures("bob", 1).unwrap().1, [1_061, 106_146]);
    // Planted (the first text's accumulator): he is paid less than his part.
    let narrow = at(
        "exit-queue-last-joiner",
        25,
        Faults::one(Fault::ExitAccNarrow),
    )
    .s2
    .exit_figures("bob", 1)
    .unwrap()
    .1;
    assert!(narrow[0] < 1_061 && narrow[1] < 106_146, "{narrow:?}");
}

/// Rule 18's bound, typed: a generation takes a request only while its
/// stake units stay under 2^112. After alice's 2^40 shares are netted to
/// one, `QS` = 2^72 for `QR` = 1; a request of V shares gets V * 2^72 units.
/// V = 2^40 - 2: 2^72 + (2^40 - 2) * 2^72 = 2^112 - 2^72, under it.
/// V = 2^40 - 1: 2^112 exactly: a new generation.
#[test]
fn a_generation_takes_joiners_under_its_bound_only() {
    let m = state("exit-queue-bound", 10);
    let (one, two) = (&m.s2.markets[&1].queue, &m.s2.markets[&2].queue);
    assert_eq!(
        (one.qg, one.gens[&1].qs, one.gens[&1].qr),
        (1, (1u128 << 112) - (1u128 << 72), (1u64 << 40) - 1)
    );
    assert_eq!(
        (two.qg, two.gens[&1].qs, two.gens[&1].qr),
        (2, 1u128 << 72, 1)
    );
    assert_eq!(
        (two.gens[&2].qs, two.gens[&2].qr),
        ((((1u128 << 40) - 1) << 32), (1 << 40) - 1)
    );
    // Planted: the bound is not looked at, and generation 1 of market 2 holds 2^112 units.
    let m = at("exit-queue-bound", 10, Faults::one(Fault::ExitCapIgnored));
    assert_eq!(
        (
            m.s2.markets[&2].queue.qg,
            m.s2.markets[&2].queue.gens[&1].qs
        ),
        (1, 1u128 << 112)
    );
    assert!(check_invariants_of(&m).unwrap_err().starts_with("rule 18"));
    // One slice, split: T = 4 * 10^12 + 2^40 shares; 50,000 ppm a day over 60 s is
    // floor(50,000 * 5,099,511,627,776 * 60 / (86,400 * 10^6)) = 177,066,375 shares. In market 2
    // one of them is alice's last (generation 1, the older), 177,066,374 are of generation 2.
    let m = state("exit-queue-bound", 12);
    let two = &m.s2.markets[&2].queue;
    assert_eq!(
        (two.retired, two.gens[&1].qr, two.gens[&2].qr),
        (
            (1u64 << 40) - 1 + 177_066_375,
            0,
            (1u64 << 40) - 1 - 177_066_374
        )
    );
    // Planted: the share that cannot be split goes to the newest.
    let m = at(
        "exit-queue-bound",
        12,
        Faults::one(Fault::SliceLeftoverNewest),
    );
    assert_eq!(m.s2.markets[&2].queue.gens[&1].qr, 1);
    // `exit queue busy`, and the same request a second later.
    let v = run("exit-queue-busy");
    assert_eq!(refused(&v, 6), "exit queue busy");
    assert!(v["steps"][7]["expect"]["refused"].is_null());
    assert!(
        at("exit-queue-busy", 7, Faults::one(Fault::ExitBusyIgnored))
            .s2
            .markets[&1]
            .queue
            .live()
            .len()
            == 2
    );
}

/// Two generations with shares waiting share a slice pro rata. Before the
/// slice generation 1 holds 2^20 + 4 = 1,048,580 shares and generation 2
/// 2^30 = 1,073,741,824. T = 4 * 10^12 + 3 * 2^30 + 1,000 = 4,003,221,226,472:
/// the slice is floor(50,000 * T * 60 / (86,400 * 10^6)) = 139,000,737 shares.
/// Generation 1: floor(139,000,737 * 1,048,580 / 1,074,790,404) = 135,610 and
/// the one share that cannot be split, 135,611; generation 2: 138,865,126.
#[test]
fn a_slice_is_shared_by_the_generations_pro_rata() {
    let before = state("exit-queue-generations", 10);
    let q = &before.s2.markets[&1].queue;
    assert_eq!(
        (q.gens[&1].qr, q.gens[&2].qr, before.markets[&1].t),
        (1_048_580, 1_073_741_824, 4_003_221_226_472)
    );
    assert_eq!(135_610 + 138_865_126 + 1, 139_000_737);
    let m = state("exit-queue-generations", 11);
    let q = &m.s2.markets[&1].queue;
    assert_eq!(
        (1_048_580 - q.gens[&1].qr, 1_073_741_824 - q.gens[&2].qr),
        (135_611, 138_865_126)
    );
    // Planted: the oldest generation is paid first, whole.
    let m = at(
        "exit-queue-generations",
        11,
        Faults::one(Fault::SliceOldestOnly),
    );
    assert_eq!(m.s2.markets[&1].queue.gens[&1].qr, 0);
    // Alice's row moves from generation 1 to generation 2 with the shares of it that still
    // waited there; only her 1,000 new shares are sent. Generation 1 keeps dave's row: his
    // stake of 3 * 2^72 units is all of it now, and nothing of his row changed.
    let v = run("exit-queue-generations");
    assert_eq!(
        transfers(&v, 12),
        vec![t("ex.alice.16.0", "ex.ex.21.1", 3, "1000")]
    );
    let (was, is) = (
        state("exit-queue-generations", 12),
        state("exit-queue-generations", 13),
    );
    let dave = ("dave".to_string(), 1);
    assert_eq!(was.s2.exits[&dave], is.s2.exits[&dave]);
    assert_eq!(
        (
            is.s2.exits[&dave].stake,
            is.s2.markets[&1].queue.gens[&1].qs
        ),
        (3u128 << 72, 3u128 << 72)
    );
    assert_eq!(is.s2.exits[&("alice".to_string(), 1)].g, 2);
    // Planted: the shares that moved with her wait in both generations.
    let m = at(
        "exit-queue-generations",
        13,
        Faults::one(Fault::ExitMoveDoubles),
    );
    assert!(check_invariants_of(&m).unwrap_err().starts_with("I5'"));
}

/// Three generations: 128, 128 and 2^44 shares wait; T = 5 * 2^44 =
/// 87,960,930,222,080 and `exit_rate_ppm` is 160,000. Ten minutes:
/// floor(160,000 * T * 600 / (86,400 * 10^6)) = floor(T / 900) =
/// 97,734,366,913 shares. Pro rata to 128 of 2^44 + 256 waiting:
/// 97,734,366,913 * 128 / 17,592,186,044,672 = 0.711, twice; and
/// 97,734,366,911.58 for generation 3. The floors are 0, 0 and
/// 97,734,366,911: two shares over, one each to the oldest.
#[test]
fn what_a_slice_cannot_split_goes_one_share_each_to_the_oldest() {
    assert_eq!(
        160_000u128 * 87_960_930_222_080 * 600 / 86_400_000_000,
        97_734_366_913
    );
    assert_eq!(97_734_366_913u128 * 128 / 17_592_186_044_672, 0);
    assert_eq!(
        97_734_366_913u128 * (1 << 44) / 17_592_186_044_672,
        97_734_366_911
    );
    let waits = |m: &Model| {
        m.s2.markets[&1]
            .queue
            .gens
            .values()
            .map(|g| g.qr)
            .collect::<Vec<u64>>()
    };
    let before = state("exit-queue-three-generations", 10);
    assert_eq!(
        (waits(&before), before.markets[&1].t),
        (vec![128, 128, 1 << 44], 87_960_930_222_080)
    );
    // Generation 2 holds 2^75 units for its 128 shares: dave's 2^44 shares would be 2^112 units.
    assert_eq!(before.s2.markets[&1].queue.gens[&2].qs, 1 << 75);
    assert_eq!(
        waits(&state("exit-queue-three-generations", 11)),
        vec![127, 127, (1 << 44) - 97_734_366_911]
    );
    // Planted: both to the oldest.
    assert_eq!(
        waits(&at(
            "exit-queue-three-generations",
            11,
            Faults::one(Fault::SliceLeftoverToOne)
        )),
        vec![126, 128, (1 << 44) - 97_734_366_911]
    );
    // Planted: one each beginning with the newest. (It had bent carol's entry too: the one share
    // her netting could not split stayed in generation 1, which held 129 to generation 2's 127.)
    assert_eq!(
        waits(&at(
            "exit-queue-three-generations",
            10,
            Faults::one(Fault::SliceLeftoverNewest)
        )),
        vec![129, 127, 1 << 44]
    );
    assert_eq!(
        waits(&at(
            "exit-queue-three-generations",
            11,
            Faults::one(Fault::SliceLeftoverNewest)
        )),
        vec![129, 126, (1 << 44) - 97_734_366_912]
    );
    // Every share retired is paid for at the pool's figures, an atom of each token a share:
    // dave, alone in generation 3 with 2^44 * 2^32 = 2^76 units, may claim 97,734,366,911 of each
    // (a power of two divides 2^160: nothing is left of the division).
    let m = state("exit-queue-three-generations", 11);
    assert_eq!(
        m.s2.exit_figures("dave", 1).unwrap().1,
        [97_734_366_911, 97_734_366_911]
    );
}

/// timeless-2: the two `timeless-2-…-apart` vectors as the model answers
/// them under `faults`, with the times and C1's own events (7, 8) taken
/// out: the first step whose result, refusal, transfers or other events
/// differ, if any.
fn apart(faults: Faults) -> Option<usize> {
    fn strip(v: &mut serde_json::Value) {
        use serde_json::Value;
        match v {
            Value::Object(o) => {
                o.remove("time");
                o.remove("queries");
                match o.get("name").and_then(Value::as_str) {
                    // (market, side, base, quote, fee, poolBase, levels, px, time, seq)
                    Some("traded") => drop(o["fields"].as_array_mut().unwrap().remove(8)),
                    // (market, X, Y, T, FX, FY, time)
                    Some("poolChanged") => drop(o["fields"].as_array_mut().unwrap().remove(6)),
                    _ => {}
                }
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => {
                a.retain(|e| !matches!(e["name"].as_str(), Some("clockChanged" | "debtChanged")));
                a.iter_mut().for_each(strip);
            }
            _ => {}
        }
    }
    let play = |name: &str| {
        let mut v = vector::write(&file(name), faults).unwrap_or_else(|t| panic!("{name}: {t}"));
        strip(&mut v);
        v["steps"].as_array().unwrap().clone()
    };
    let (a, b) = (
        play("timeless-2-a-second-apart"),
        play("timeless-2-five-years-apart"),
    );
    assert_eq!(a.len(), b.len());
    (0..a.len()).find(|i| a[*i] != b[*i])
}

/// T0 for stage 2: with margin, the band, borrowing, covers and the queue
/// open, the same steps a second and five years apart differ only by what
/// C1 does.
#[test]
fn nothing_but_the_clock_depends_on_the_time() {
    assert_eq!(apart(Faults::NONE), None);
    // No vanity: a fill that depends on the block time (planted: levels are
    // hidden from the year 2033 on) parts the two at carol's last sale.
    assert_eq!(apart(Faults::one(Fault::TimeMatters)), Some(18));
}

/// shares-2: `shares-2-on-share-token` and `shares-2-on-plain-token` as the
/// model answers them under `faults`, with the token numbers taken out
/// (the base of market 2 is token 3 in one and 5 in the other): the first
/// step whose result, refusal, transfers or events differ, if any.
fn twins(faults: Faults) -> Option<usize> {
    fn strip(v: &mut serde_json::Value) {
        use serde_json::Value;
        match v {
            Value::Object(o) => {
                o.remove("queries");
                if o.contains_key("from") {
                    o.remove("token");
                }
                let names_a_token = matches!(
                    o.get("name").and_then(Value::as_str),
                    Some("debtChanged" | "covered" | "lossBooked")
                );
                if names_a_token && o["fields"][1] != 2 {
                    // (market, token, ...): the base, whatever its number.
                    o["fields"][1] = Value::from("base");
                }
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => {
                // Event 0 names the three tokens of a market.
                a.retain(|e| e["name"].as_str() != Some("marketCreated"));
                a.iter_mut().for_each(strip);
            }
            _ => {}
        }
    }
    let play = |name: &str| {
        let mut v = vector::write(&file(name), faults).unwrap_or_else(|t| panic!("{name}: {t}"));
        strip(&mut v);
        v["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["expect"].clone())
            .collect::<Vec<_>>()
    };
    let (a, b) = (
        play("shares-2-on-share-token"),
        play("shares-2-on-plain-token"),
    );
    assert_eq!(a.len(), b.len());
    (0..a.len()).find(|i| a[*i] != b[*i])
}

/// D 1.11 for stage 2: a market on a share token is a market like any
/// other, through a borrow, a cover step, the queue and a `payBack`.
#[test]
fn a_market_on_a_share_token_is_a_market() {
    assert_eq!(twins(Faults::NONE), None);
    // No vanity: a test of what a token is (planted: no borrowing on a share
    // token's market) parts the twins at bob's margin take.
    assert_eq!(twins(Faults::one(Fault::ShareTokenNotLent)), Some(6));
}

fn check_invariants_of(m: &Model) -> Result<(), String> {
    ex_model::check::check_state(m)
}

/// Rule 20, typed: BORROW (4) needs BAND (2), COVER (8) and QUEUE (32); LEND (16) needs
/// BORROW; what this build has is MARGIN | BAND | BORROW | COVER | LEND | QUEUE = 63
/// (19 Dec: LEND is in it, the build has lend orders; found by the stage 2 service's
/// builder, whose build answers `setOpen(16)` with `missing part`).
#[test]
fn the_parts_this_build_has() {
    let mut m = state("clock-average", 1);
    let open = |bits| Action::Two(ex_model::stage2::Action2::SetOpen { bits });
    assert_eq!(m.s2.built, 63);
    // LEND is a part the build has: alone, or with MARGIN alone, it lacks BORROW.
    assert_eq!(m.step(2000, "ex", &open(16)).unwrap_err(), "missing part");
    assert_eq!(m.step(2000, "ex", &open(17)).unwrap_err(), "missing part");
    // A part of 2g is not in the build.
    assert_eq!(m.step(2000, "ex", &open(64)).unwrap_err(), "not built");
    // The same two on a build WITHOUT lend orders (the bits as they were until 19 Dec,
    // put by hand): `not built`, and kind 2 is no kind there.
    let mut old = m.clone();
    old.s2.built = 47;
    assert_eq!(old.step(2000, "ex", &open(16)).unwrap_err(), "not built");
    assert_eq!(old.step(2000, "ex", &open(17)).unwrap_err(), "not built");
    assert_eq!(
        m.step(2000, "ex", &open(3 | 4)).unwrap_err(),
        "missing part"
    );
    assert_eq!(m.step(2000, "bob", &open(1)).unwrap_err(), "not owner");
    // With every part built (a later build): BORROW without QUEUE is refused...
    m.s2.built = 1023;
    assert_eq!(
        m.step(2000, "ex", &open(2 | 4 | 8)).unwrap_err(),
        "missing part"
    );
    assert!(m.step(2000, "ex", &open(2 | 4 | 8 | 32)).is_ok());
    // ...unless the fault of the family is planted.
    m.faults = Faults::one(Fault::BorrowOpensWithoutQueue);
    assert!(m.step(2000, "ex", &open(2 | 4 | 8)).is_ok());
}

/// actions-2.md section 7, C3, first pin, from the model: `rate = 50,000`,
/// nothing owed (`u = 0`): `dev = 125,000 * (0 - 105,573) / 105,573 =
/// -125,000`, clamped to -50,000: `50,000 - 50,000 * 50,000 / 1,000,000 =
/// 47,500`. And the gate: with BORROW closed five periods change nothing;
/// the rate of a market starts at the time BORROW opened (19,001), so the
/// step falls due at 22,601 and not a second earlier.
#[test]
fn the_rate_starts_when_borrowing_opens() {
    assert_eq!(50_000u64 - 50_000 * 50_000 / 1_000_000, 47_500);
    let rate = |steps, faults| {
        let m = at("rate-gate", steps, faults);
        let d = &m.s2.markets[&1].debt;
        ((d[0].rate, d[0].stepped), (d[1].rate, d[1].stepped))
    };
    // Five periods after `createMarket`, BORROW closed: as made.
    assert_eq!(rate(2, Faults::NONE), ((50_000, 1_000), (50_000, 1_000)));
    // BORROW opened at 19,001; the clock step of 20,801 starts the rate there.
    assert_eq!(rate(4, Faults::NONE), ((50_000, 19_001), (50_000, 19_001)));
    assert_eq!(19_001 + 3_600, 22_601);
    assert_eq!(rate(5, Faults::NONE), ((47_500, 22_601), (47_500, 22_601)));
    // Planted: the rate steps from `createMarket`. Five steps of 5% down by
    // 19,000 (50,000; 47,500; 45,125; 42,869; 40,726; 38,690), and a sixth by 22,601.
    let planted = Faults::one(Fault::RateBeforeBorrow);
    assert_eq!(rate(2, planted), ((38_690, 19_000), (38_690, 19_000)));
    assert_ne!(rate(5, planted), rate(5, Faults::NONE));
    // Three periods in one clock step are three steps (`rate-idle`, its poke at 19,000)...
    let idle = |faults| at("rate-idle", 6, faults).s2.markets[&1].debt[0].rate;
    assert_eq!(idle(Faults::NONE), 38_690);
    // ...and not one step a block.
    assert_eq!(idle(Faults::one(Fault::RateOneStepPerBlock)), 42_869);
}

// ----- 2c -------------------------------------------------------------------------

/// actions-2.md section 7, C4: `SD = 1,000,000,000`, `rate = 50,000`,
/// `dt = 3,600`, `icarry = 0`. `num = 10^9 * 50,000 * 3,600 = 1.8 * 10^17`;
/// over `YEAR * PPM = 31,536,000 * 10^6 = 3.1536 * 10^13`: `I = 5,707`
/// (5,707 * 3.1536 * 10^13 = 179,975,952,000,000,000) and the rest,
/// `icarry = 24,048,000,000,000`. First the function, then the model: the
/// vector's poke at 4600, with the 5,707 in the pot and nowhere else.
#[test]
fn the_pinned_interest() {
    assert_eq!(
        ex_model::debt::interest(1_000_000_000, 50_000, 3_600, 3_600, 0),
        (5_707, 24_048_000_000_000)
    );
    // A gap over `accrue_max` charges `accrue_max`.
    assert_eq!(
        ex_model::debt::interest(1_000_000_000, 50_000, 86_400, 3_600, 0),
        (5_707, 24_048_000_000_000)
    );
    let before = at("interest-pin", 6, Faults::NONE);
    let after = at("interest-pin", 7, Faults::NONE);
    let d = |m: &Model| m.s2.markets[&1].debt[1].clone();
    assert_eq!(
        (d(&before).sd, d(&before).icarry, d(&before).rate),
        (1_000_000_000, 0, 50_000)
    );
    assert_eq!(
        (d(&after).sd, d(&after).icarry),
        (1_000_005_707, 24_048_000_000_000)
    );
    // The same clock step's C3 came after: u = 1% of the pool's quote, under the target: 5% down.
    assert_eq!(d(&after).rate, 47_500);
    assert_eq!(after.markets[&1].fy - before.markets[&1].fy, 5_707);
    // The fault of the family: charged at the rate after the step, 47,500:
    // 10^9 * 47,500 * 3,600 / 3.1536 * 10^13 = 5,422.37...
    let planted = at("interest-pin", 7, Faults::one(Fault::InterestAfterStep));
    assert_eq!(d(&planted).sd, 1_000_005_422);
}

/// The carry: 3,600 clock steps of 1 s charge the atoms one step of
/// 3,600 s charges (no rate step falls inside: the rate's period ends at
/// the last of them), 5,707, and none of the fractions between is lost.
/// The carried fraction itself is NOT the same: each second is charged on
/// the debt as it stands, so the seconds after the first atoms were added
/// carry interest on that interest: 0.016 of an atom more over this hour
/// (5,707 atoms at 5% a year for half an hour on average: 5,707 * 50,000 *
/// 1,800 / 3.1536 * 10^13 = 0.0163).
#[test]
fn an_hour_of_seconds_is_an_hour() {
    let mut m = at("interest-pin", 6, Faults::NONE);
    let poke = Action::Two(ex_model::stage2::Action2::Poke { market: 1 });
    for time in 1_001..=4_600 {
        m.apply(time, "carol", &poke).expect("a poke");
    }
    let once = at("interest-pin", 7, Faults::NONE);
    let d = |m: &Model| (m.s2.markets[&1].debt[1].sd, m.markets[&1].fy);
    assert_eq!(d(&m), d(&once));
    assert_eq!(d(&m).0, 1_000_005_707);
    let (seconds, hour) = (
        m.s2.markets[&1].debt[1].icarry,
        once.s2.markets[&1].debt[1].icarry,
    );
    assert_eq!(hour, 24_048_000_000_000);
    // 0.0163 of an atom, in units of 1 / (YEAR * PPM) of an atom.
    assert_eq!(seconds - hour, 513_466_850_000);
    assert!((seconds - hour) * 1_000 / (31_536_000u64 * 1_000_000) == 16);
}

/// actions-2.md section 7, M4 (a): a pool of `X = Y`, `C = 1,250` base,
/// `D = 1,000` quote: holds; `C = 1,249`: fails. (a) asks `C * R[quote] *
/// PPM >= D * R[base] * 1,250,000`: 1,250 * 10^6 = 1,000 * 1,250,000. The
/// pool is 1,000,000 of each, so nothing else of M4 is near: the pool
/// alone holds it ((b): 1,250 * 999,000^2 / 10^12 = 1,247 >= 1,057), the
/// least debt is 100, the debt limit 500,000.
#[test]
fn the_pinned_creation_margin() {
    let mut m = state("clock-average", 0);
    let make = Action::CreateMarket {
        base: 1,
        quote: 2,
        base_amount: 1_000_000,
        quote_amount: 1_000_000,
        fee_ppm: 1000,
    };
    let mk = match m.apply(2_000, "alice", &make).expect("the market").result {
        Answer::Number(n) => n,
        other => panic!("{other:?}"),
    };
    let debt = &mut m.s2.markets.get_mut(&mk).expect("its stage 2 row").debt[1];
    (debt.sd, debt.ds) = (1_000, 1_000u128 << 32);
    let position = |c: u64| ex_model::stage2::Position {
        held: [c, 0],
        ds: [0, 1_000u128 << 32],
        lend_orders: 0,
        due: [0, 0],
    };
    assert_eq!(m.debt(mk, 1, 1_000u128 << 32), 1_000);
    assert_eq!(m.creation(mk, 1, &position(1_250), None), Ok(()));
    assert_eq!(
        m.creation(mk, 1, &position(1_249), None),
        Err("over the margin limit")
    );
    // The line (M3) is far under it: `C * z^2 * PPM >= D * KR * FF` with
    // z = 999,000 and FF = 1,057,000: C >= 1,057 * 10^12 / 999,000^2 = 1,059.1.
    assert!(m.inside_position(mk, &position(1_060)));
    assert!(!m.inside_position(mk, &position(1_059)));
}

/// M3 with `z <= 0`: when everything the pool holds of the token is owed,
/// no collateral is inside the line; one atom of reserve over the debt and
/// enough collateral is.
#[test]
fn nothing_is_inside_a_line_with_no_reserve_left() {
    let m = at("m-move-line", 5, Faults::NONE);
    let mut line = m.line(1, 1);
    line.sd = line.rr;
    assert!(!line.inside(u64::MAX, 1, 0));
    line.sd = line.rr + 5;
    assert!(!line.inside(u64::MAX, 1, 0));
    // Depth reached brings it back: z = RR + B - SD.
    assert!(line.inside(u64::MAX, 1, line.rr as u128));
    line.sd = 0;
    assert!(line.inside(u64::MAX, 1, 0));
}

/// Rule 12 with debt is M3's test, not M4's: the amount `m-move-line`
/// takes back leaves bob under the creation margin (1.25) and over the
/// line. With the family's fault planted the same `toSpot` is refused.
#[test]
fn collateral_leaves_down_to_the_line_not_the_creation_margin() {
    let v = run("m-move-line");
    assert_eq!(refused(&v, 5), "over the margin limit");
    assert_eq!(refused(&v, 6), "over the margin limit");
    assert!(v["steps"][7]["expect"]["refused"].is_null());
    let m = at("m-move-line", 8, Faults::NONE);
    let p = m.s2.positions[&("bob".to_string(), 1)].clone();
    let (c, d) = (p.held[0] as u128, m.debt(1, 1, p.ds[1]) as u128);
    let (x, y) = (m.markets[&1].x as u128, m.markets[&1].y as u128);
    // Collateral at the pool's price over the debt, in ppm: between FF (1,057,000) and 1,250,000.
    let margin = c * y * 1_000_000 / (d * x);
    assert!((1_057_000..1_100_000).contains(&margin), "{margin}");
    let planted = at("m-move-line", 8, Faults::one(Fault::ToSpotByCreation));
    assert_eq!(
        planted.s2.positions[&("bob".to_string(), 1)].held[0],
        15_000_000,
        "with the fault nothing left the margin account"
    );
}

/// K6's third stage, and its order. No vector reaches `LOST` (a script
/// cannot bring a reserve to its floor with debt still owed) and none
/// has lenders' interest owed before 2e, so this is a state set by hand
/// on `loss-pot-then-reserve`: bob's collateral is gone (the row and its
/// count), the quote pot holds 500, the quote reserve stands 1,000 over
/// its floor, 700 is owed to lenders. One cover step books all he owes
/// as a loss: the pot, then the reserve to its floor, then `LOST`;
/// `OWED` is not touched. Answers (pot, reserve over its floor, LOST,
/// OWED, what bob owed, event 15's last figure, the query's `lost`).
fn a_loss_on_a_state_set_by_hand(faults: Faults) -> (u64, u64, u64, u64, u64, u64, u64) {
    use ex_model::math::MIN_RESERVE;
    use ex_model::stage2::Action2;
    use ex_model::Address;
    // (Run 5: the vector is the by-hand market with the band off; its first seven steps
    // end with carol's sale, in the block of time 1,006.)
    let mut m = at("loss-pot-then-reserve", 7, faults);
    let bob = ("bob".to_string(), 1);
    let owed_by_bob = m.debt(1, 1, m.s2.positions[&bob].ds[1]);
    assert!(owed_by_bob > 500_000_000, "{owed_by_bob}");
    m.s2.positions.get_mut(&bob).unwrap().held[0] = 0;
    m.ledger
        .rows
        .get_mut(&(Address::margin("bob", 1), 1))
        .unwrap()
        .amount = 0;
    {
        let mk = m.markets.get_mut(&1).unwrap();
        mk.fy = 500;
        mk.y = MIN_RESERVE + 1_000;
        // (A reserve set by hand: the kept product with it, as an entry or exit sets it.)
        mk.k = mk.x as u128 * mk.y as u128;
    }
    m.s2.markets.get_mut(&1).unwrap().debt[1].owed = 700;
    // In the block of the vector's last step taken (1006): no interest is added to the pot.
    let (next, out) = m
        .step(
            1_006,
            "dave",
            &Action::Two(Action2::Cover { market: 1, max: 1 }),
        )
        .expect("the cover");
    assert_eq!(out.more.losses.len(), 1);
    assert_eq!(
        next.s2.positions.get(&bob).map_or(0, |p| p.ds[1]),
        0,
        "his shares are gone"
    );
    let d = &next.s2.markets[&1].debt[1];
    assert_eq!(d.sd, 0, "nobody else owed quote");
    // Event 15's last figure, and what the query answers as `lost` (the vectors' own text
    // of the answer, `vector2::finals`).
    let told = out
        .more
        .events
        .iter()
        .find_map(|e| match e {
            ex_model::stage2::Event2::LossBooked { to_lost, .. } => Some(*to_lost),
            _ => None,
        })
        .expect("event 15");
    let mut queries = vec![];
    ex_model::vector2::finals(&next, &mut queries);
    let text = serde_json::to_string(&queries).expect("the answers");
    let answered = text
        .split("\"lost\":\"")
        .skip(1)
        .filter_map(|s| s.split('"').next()?.parse::<u64>().ok())
        .max()
        .expect("the query answers `lost`");
    (
        next.markets[&1].fy,
        next.markets[&1].y - MIN_RESERVE,
        d.lost,
        d.owed,
        out.more.losses[0].2,
        told,
        answered,
    )
}

#[test]
fn a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost() {
    let (pot, over_floor, lost, owed, loss, told, answered) =
        a_loss_on_a_state_set_by_hand(Faults::NONE);
    assert_eq!((pot, over_floor, owed), (0, 0, 700));
    // 19 Dec: NO VECTOR REACHES `LOST` ANY MORE. A trade's pool leg leaves the reserve its
    // floor above what is lent (shape (a)), so the reserve takes a whole loss, also in the
    // by-hand vectors (`loss-reaches-lost` now ends with nothing lost). What says LOST,
    // event 15's last figure and the query's `lost`, is held HERE on the state set by hand.
    assert!(lost > 0);
    assert_eq!((told, answered), (lost, lost));
    let untold = a_loss_on_a_state_set_by_hand(Faults::one(Fault::LostUntold));
    assert_eq!((untold.2, untold.5, untold.6), (lost, 0, lost));
    let unanswered = a_loss_on_a_state_set_by_hand(Faults::one(Fault::LostUnanswered));
    assert_eq!((unanswered.2, unanswered.5, unanswered.6), (lost, lost, 0));
    assert_eq!(
        lost,
        loss - 1_500,
        "what the pot and the reserve could not pay"
    );
    // No vanity: the planted fault of K6 changes these figures.
    // (`LossFromOwed`, the loss taken from the lenders' interest first, is RETIRED: run 5,
    // the 22:30 decision, H: the service builds no K6, and no detector reads who pays.)
    let reserve_first = a_loss_on_a_state_set_by_hand(Faults::one(Fault::LossReserveFirst));
    assert_eq!(
        (reserve_first.0, reserve_first.2),
        (500, loss - 1_000),
        "planted: the pot is passed over"
    );
}

/// Section 6 with run 5's (xi): what a lend order's `claim` and `cancel`
/// send, and that the CHECKER holds it (I13), not only the file.
///
/// The level at 98.875 (791/8): the three orders offer
/// ceil(4,000,007 * 791 / 8) = 395,500,693 and twice
/// ceil(1,011,383 * 791 / 8) = 100,000,495: 595,501,683 quote. The level
/// buys floor(595,501,683 * 8 / 791) = 6,022,773 base and pays
/// floor(6,022,773 * 791 / 8) = 595,501,680: 3 atoms are left, less than
/// the price of one base atom, and the generation closes with them.
/// Of the 3 the large order has floor(3 * 395,500,693 / 595,501,683) = 1,
/// the small ones floor(3 * 100,000,495 / 595,501,683) = 0: 2 are dust.
/// Of the 6,022,773 base the large order has 4,000,006 and the small ones
/// 1,011,383 each (rounded down): 1 is dust.
#[test]
fn a_lend_orders_claim_and_cancel_keep_their_bound() {
    use vector::Trouble;
    assert_eq!((4_000_007u64 * 791).div_ceil(8), 395_500_693);
    assert_eq!((1_011_383u64 * 791).div_ceil(8), 100_000_495);
    assert_eq!(595_501_683u64 * 8 / 791, 6_022_773);
    assert_eq!(6_022_773u64 * 791 / 8, 595_501_680);
    assert_eq!(3 * 395_500_693u64 / 595_501_683, 1);
    assert_eq!(3 * 100_000_495u64 / 595_501_683, 0);
    assert_eq!(6_022_773u128 * 395_500_693 / 595_501_683, 4_000_006);
    assert_eq!(6_022_773u128 * 100_000_495 / 595_501_683, 1_011_383);

    let v = run("bounds-lend-order");
    let (level, paid, pool) = ("ex.ex.19.4298965783", "ex.ex.22.1", "ex.ex.18.1");
    // A claim that is not the generation's last: the proceeds and the interest.
    assert_eq!(transfers(&v, 13).len(), 2);
    assert_eq!(transfers(&v, 13)[0], t(paid, "ex.carol.16.0", 1, "1011383"));
    assert_eq!(transfers(&v, 14).len(), 2);
    // The last order of the closed generation: FIVE.
    let last = transfers(&v, 15);
    assert_eq!(last.len(), 5, "{last:?}");
    assert_eq!(
        last[..4],
        [
            t(paid, "ex.dave.16.0", 1, "4000006"),
            t(level, "ex.dave.16.0", 2, "1"),
            t(level, pool, 2, "2"),
            t(paid, pool, 1, "1"),
        ]
    );
    assert_eq!(
        (last[4].0.as_str(), last[4].1.as_str(), last[4].2),
        (pool, "ex.dave.16.0", 2)
    );
    // The last order of an open generation, cancelled: four.
    assert_eq!(transfers(&v, 16).len(), 4);

    // The checker. With the interest in two transfers the claim of the
    // closed generation's last order sends 6: I13 names the 5 it holds.
    match vector::check(
        &file("bounds-lend-order"),
        Faults::one(Fault::InterestInTwo),
    ) {
        Err(Trouble::Invariant(15, text)) => {
            assert!(text.contains("I13") && text.contains("at most 5"), "{text}")
        }
        other => panic!("{other:?}"),
    }
    // The same script without the three claims: the cancel of the open
    // generation's last order is the first to pay interest, and I13 holds 4 there.
    let mut short = file("bounds-lend-order");
    short["steps"].as_array_mut().unwrap().drain(13..16);
    vector::write(&short, Faults::NONE).expect("the script without the claims");
    match vector::write(&short, Faults::one(Fault::InterestInTwo)) {
        Err(Trouble::Invariant(13, text)) => {
            assert!(text.contains("I13") && text.contains("at most 4"), "{text}")
        }
        other => panic!("{other:?}"),
    }
}

// Run 5, the coordinator's 21:50 decision, C and D (NO THINNING). The tests of the level's
// batches of notices (`a_run_out_notice_takes_nothing_from_the_next`,
// `a_levels_notices_stand_in_two_batches`, `a_third_batch_of_notices_is_never_needed` and its
// schedules, `a_lowered_notice_period_leaves_no_shares_behind`) went with the batches: a
// noticed order counts whole until it has left, the level keeps `SL` and `SN` and no batch,
// base or side. Commit 4954408f82 has them as the measured alternative.
/// A vector's step `n` played on the state before it, with `faults` planted for that step.
fn played(name: &str, n: usize, faults: Faults) -> Result<(Model, ex_model::Outcome), String> {
    let v = file(name);
    let step = &v["steps"][n];
    let mut m = at(name, n, Faults::NONE);
    m.faults = faults;
    let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
    m.step(
        step["time"].as_u64().unwrap() as u32,
        step["sender"].as_str().unwrap(),
        &act,
    )
}

/// The positions of market 1 that are outside their line, by name.
fn outside_of(m: &Model) -> Vec<String> {
    m.s2.positions
        .iter()
        .filter(|((_, mk), p)| *mk == 1 && !m.inside_position(1, p))
        .map(|((who, _), _)| who.clone())
        .collect()
}

/// The cover steps of an outcome: who, sold, raised, penalty, reward.
fn steps_of(o: &ex_model::Outcome) -> Vec<(String, u64, u64, u64, u64)> {
    o.more
        .covers
        .iter()
        .map(|c| (c.account.clone(), c.sold, c.raised, c.penalty, c.reward))
        .collect()
}

/// Event 18 of an outcome: the action's code and the order.
fn waits_of(o: &ex_model::Outcome) -> Vec<(u8, u64)> {
    o.more
        .events
        .iter()
        .filter_map(|e| match e {
            ex_model::stage2::Event2::CoversFirst { action, order, .. } => Some((*action, *order)),
            _ => None,
        })
        .collect()
}

/// The lend level of the bid at 99: `SL`, `SN`, and its counted size as W reads it.
fn level_of(m: &Model) -> (u128, u128, Vec<u64>) {
    let row =
        m.s2.lend
            .iter()
            .find(|((key, _), _)| key.2 == ex_model::Price { m: 792, x: -3 }.rank())
            .map(|(_, lg)| (lg.sl, lg.sn))
            .unwrap_or_default();
    (row.0, row.1, m.walk_w(1, 1).iter().map(|l| l.2).collect())
}

/// Run 5, the coordinator's 21:50 decision, C (NO THINNING), the vector `notice-whole` by
/// typed figures. Dave's bid at 99 (order 2: 50,000,000 quote, 4,950,000,000 shares) is the
/// level bob stands on. From his `giveNotice` (step 18; its end 87,418, fixed) the level's
/// row is `SL` 4,950,000,000, `SN` 4,950,000,000 and W counts the order WHOLE: at the
/// notice, twelve hours on, 100 s before the end and at the end, with nobody outside and
/// no cover. It earns nothing: 44 of interest at the notice, 44 at the end. At the end
/// (step 27) anybody's `endNotice` is its LEAVING: one cover of bob FIRST, the least after
/// which he is inside without the order (2,183,982 base sold for 218,194,367 quote, penalty
/// 2,183 to the pool's fee pot, nobody rewarded); then the order leaves the count (the
/// level's row 0, 0), rests on as an ordinary order, and nobody is outside.
#[test]
fn the_noticed_order_counts_whole_until_it_has_left() {
    let name = "notice-whole";
    let v = file(name);
    const SHARES: u128 = 4_950_000_000;
    for n in [19, 23, 24, 26, 27] {
        let m = at(name, n, Faults::NONE);
        assert_eq!(
            level_of(&m),
            (SHARES, SHARES, vec![4_950_000_000, 4_000_000_000]),
            "before step {n}"
        );
        assert!(outside_of(&m).is_empty(), "before step {n}");
    }
    // PLANTED (NoticeCountedLess): the level leaves its shares under notice out of its
    // count: bob is outside from the notice on, a day before the order may leave.
    let less = at(name, 19, Faults::one(Fault::NoticeCountedLess));
    assert_eq!(level_of(&less).2, [0, 4_000_000_000]);
    assert_eq!(outside_of(&less), ["bob"]);
    assert!(vector::check(&v, Faults::one(Fault::NoticeCountedLess)).is_err());
    // PLANTED (NoticedEarns): the checker's `LIN` at the notice.
    match vector::write(&v, Faults::one(Fault::NoticedEarns)) {
        Err(vector::Trouble::Invariant(18, t)) => assert_eq!(
            t,
            "I11: market 1 token 1: LIN is 4950000000, the earning levels hold 0"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // Step 27, the leaving: the cover first, then the order is out of the count.
    let (m, o) = played(name, 27, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [("bob".to_string(), 2_183_982, 218_194_367, 2_183, 0)]
    );
    assert!(waits_of(&o).is_empty() && outside_of(&m).is_empty());
    assert_eq!(level_of(&m), (0, 0, vec![4_000_000_000]));
    assert!(m.orders.contains_key(&2) && m.s2.lend_orders[&2].sl == 0);
    // PLANTED (LeavesBeforeCovers): it leaves with no cover; I18 names bob.
    match vector::write(&v, Faults::one(Fault::LeavesBeforeCovers)) {
        Err(vector::Trouble::Invariant(27, t)) => assert_eq!(
            t,
            "I18: lend order 2 left the count of market 1 and bob, owing token 1, is outside its line"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // PLANTED (EndNoticeKeepsWeight): the level's `SN` keeps the shares that left.
    match vector::write(&v, Faults::one(Fault::EndNoticeKeepsWeight)) {
        Err(vector::Trouble::Invariant(27, t)) => assert!(
            t.starts_with("I11: market 1 level")
                && t.ends_with("SL 0 SN 4950000000, its orders say 0, 0"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// C of 21:50 with 22:30 E, the vector `notice-leave-waits` by typed figures: a leaving
/// whose covers do not fit one action. Bob, erin and frank stand on dave's order 2; at its
/// notice's end all three need it, and an action has two cover steps. Step 27, dave's
/// `cancel`: frank (1,872,929 base for 188,440,870 quote) and erin (1,764,260 for
/// 176,861,511) are covered; bob has had no step: NOTHING OF THE ORDER MOVES, event 18.
/// Step 28, pressed again: bob (1,657,546 for 165,595,931), and the order leaves.
#[test]
fn a_leaving_waits_for_its_covers_and_the_next_press_goes_on() {
    let name = "notice-leave-waits";
    let v = file(name);
    let (m, o) = played(name, 27, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [
            ("frank".to_string(), 1_872_929, 188_440_870, 1_872, 0),
            ("erin".to_string(), 1_764_260, 176_861_511, 1_764, 0)
        ]
    );
    assert_eq!(waits_of(&o), [(3, 2)]);
    assert!(outside_of(&m).is_empty());
    assert_eq!(
        level_of(&m),
        (
            4_950_000_000,
            4_950_000_000,
            vec![4_950_000_000, 4_000_000_000]
        )
    );
    assert_eq!(m.s2.lend_orders[&2].sl, 4_950_000_000);
    let (m, o) = played(name, 28, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [("bob".to_string(), 1_657_546, 165_595_931, 1_657, 0)]
    );
    assert!(waits_of(&o).is_empty() && outside_of(&m).is_empty());
    assert!(!m.orders.contains_key(&2));
    assert_eq!(level_of(&m), (0, 0, vec![4_000_000_000]));
    // PLANTED (LeavePastBound): the first press takes the order; bob had no step.
    match vector::write(&v, Faults::one(Fault::LeavePastBound)) {
        Err(vector::Trouble::Invariant(27, t)) => assert_eq!(
            t,
            "I18: lend order 2 left the count of market 1 and bob, owing token 1, is outside its line"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // PLANTED (LeavesBeforeCovers): no cover at all; the weakest is frank.
    match vector::write(&v, Faults::one(Fault::LeavesBeforeCovers)) {
        Err(vector::Trouble::Invariant(27, t)) => assert_eq!(
            t,
            "I18: lend order 2 left the count of market 1 and frank, owing token 1, is outside its line"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// D of 21:50, the vector `notice-end-fixed` by typed figures: a notice's end is fixed
/// when it is given. Dave's orders 2 and 3 (25,000,000 quote each) are the level bob stands
/// on. Notice for order 2 at 1,014: its end 87,414. `noticeSecs` becomes 3,600 in that
/// block; notice for order 3: its end 4,614. At 4,714 order 2 is still under notice and
/// order 3 leaves after bob's cover (1,301,119 base for 130,105,151 quote); at 87,414 order
/// 2 leaves after K1's cover of bob (100,078 for 9,993,269, reward 50) and the cover its
/// leaving causes (782,909 for 78,108,307).
#[test]
fn a_notices_end_is_fixed_when_it_is_given() {
    let name = "notice-end-fixed";
    let v = file(name);
    let ends = |m: &Model| [2u64, 3].map(|id| m.s2.lend_orders[&id].notice_ends);
    let m = at(name, 17, Faults::NONE);
    assert_eq!(ends(&m), [87_414, 4_614]);
    assert_eq!(m.s2.markets[&1].params.notice_secs, 3_600);
    assert_eq!(
        level_of(&m),
        (4_950_000_000, 4_950_000_000, vec![4_950_000_000])
    );
    // PLANTED (NoticeEndFollows): the running notice's end moves with the period.
    assert_eq!(
        ends(&at(name, 17, Faults::one(Fault::NoticeEndFollows))),
        [4_614, 4_614]
    );
    assert!(vector::check(&v, Faults::one(Fault::NoticeEndFollows)).is_err());
    assert_eq!(played(name, 17, Faults::NONE).unwrap_err(), "notice needed");
    assert_eq!(played(name, 18, Faults::NONE).unwrap_err(), "no notice");
    let (m, o) = played(name, 19, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [("bob".to_string(), 1_301_119, 130_105_151, 1_301, 0)]
    );
    assert_eq!(
        level_of(&m),
        (2_475_000_000, 2_475_000_000, vec![2_475_000_000])
    );
    let (m, o) = played(name, 20, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [
            ("bob".to_string(), 100_078, 9_993_269, 100, 50),
            ("bob".to_string(), 782_909, 78_108_307, 782, 0)
        ]
    );
    assert_eq!(level_of(&m), (0, 0, vec![]));
    assert!(outside_of(&m).is_empty());
}

/// The final query `me { orders { kind } }` names an order's kind as stage 1's schema
/// does, `enum OrderKind { STANDARD POST_ONLY LEND }` (wire 0, 1, 2). Found by the stage 2
/// service's builder (19 Dec): every kind but 0 was answered `POST_ONLY`, a lend order
/// too. At the end of `lend-leave-after-covers` alice's ask (order 1, post only) and
/// dave's lendable bid at 99 (order 2, kind 2) rest.
#[test]
fn a_lend_order_is_named_lend() {
    let name = "lend-leave-after-covers";
    let v = file(name);
    let kinds = |faults: Faults| -> Vec<(String, u8, String)> {
        let m = at(name, v["steps"].as_array().unwrap().len(), faults);
        let finals = vector::finals(&m);
        let mut out = vec![];
        for q in finals["queries"].as_array().unwrap() {
            let Some(edges) = q["answer"]["me"]["orders"]["edges"].as_array() else {
                continue;
            };
            for e in edges {
                // (The stage 2 query of the same orders has no `kind`.)
                let Some(kind) = e["node"]["kind"].as_str() else {
                    continue;
                };
                let id = e["node"]["id"].as_str().unwrap();
                let order = &m.orders[&id.parse().unwrap()];
                out.push((id.to_string(), order.kind, kind.to_string()));
            }
        }
        out
    };
    assert_eq!(
        kinds(Faults::NONE),
        [
            ("1".to_string(), 1, "POST_ONLY".to_string()),
            ("2".to_string(), 2, "LEND".to_string())
        ]
    );
    // PLANTED (LendKindPostOnly): the lend order is answered as it was until 19 Dec, and
    // the vector's final query differs.
    assert_eq!(
        kinds(Faults::one(Fault::LendKindPostOnly))[1],
        ("2".to_string(), 2, "POST_ONLY".to_string())
    );
    match vector::check(&v, Faults::one(Fault::LendKindPostOnly)) {
        Err(vector::Trouble::Differs(t)) => assert!(t.contains("kind"), "{t}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// 19 Dec, the coordinator's answer on rule C's shapes, (a): L2 FOR `cancel` IS READ AFTER
/// THE ACTION'S CLOCK STEP AND K1. The vector `lend-leave-after-covers` by typed figures.
/// Bob, erin and frank stand at their line on dave's bid at 99 (order 2); nobody reaches
/// his bid at 80 (order 3); no notice. An hour's interest puts all three outside. Step 27,
/// carol's `poke`: the clock's K1 covers frank and bob (two steps an action); erin is still
/// outside. Step 28, same block, dave's `cancel` of the bid at 99: after K1's cover of erin
/// it is still needed: `notice needed`, and nothing stands. Step 29, his `cancel` of the
/// bid at 80: K1 covers erin (99,632 base for 10,038,096 quote), and the bid, which nobody
/// needs then, leaves with its 4,000,000,000 quote.
#[test]
fn a_cancel_reads_l2_after_its_clock_step_and_covers() {
    let name = "lend-leave-after-covers";
    let v = file(name);
    let (m, o) = played(name, 27, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [
            ("frank".to_string(), 99_612, 10_040_096, 99, 49),
            ("bob".to_string(), 99_622, 10_039_096, 99, 49)
        ]
    );
    assert_eq!(outside_of(&m), ["erin"]);
    assert_eq!(played(name, 28, Faults::NONE).unwrap_err(), "notice needed");
    // A refused action changes nothing: erin is as the poke left her.
    assert_eq!(outside_of(&at(name, 29, Faults::NONE)), ["erin"]);
    let (m, o) = played(name, 29, Faults::NONE).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [("erin".to_string(), 99_632, 10_038_096, 99, 49)]
    );
    assert!(waits_of(&o).is_empty() && outside_of(&m).is_empty());
    assert!(!m.orders.contains_key(&3) && m.orders.contains_key(&2));
    assert_eq!(played(name, 30, Faults::NONE).unwrap_err(), "notice needed");
    // PLANTED (LeaveReadsFirst): L2 read before K1, as until 19 Dec: the bid at 80 is
    // `notice needed` while erin is outside, though the action's own cover frees it.
    assert_eq!(
        played(name, 29, Faults::one(Fault::LeaveReadsFirst)).unwrap_err(),
        "notice needed"
    );
    match vector::check(&v, Faults::one(Fault::LeaveReadsFirst)) {
        Err(vector::Trouble::Differs(t)) => assert!(t.contains("steps[29]"), "{t}"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // Step 28's `notice needed` is L2's own (planted LeaveNotFree: the bid at 99 leaves
    // and the checker names who is left outside without it).
    match vector::write(&v, Faults::one(Fault::LeaveNotFree)) {
        Err(vector::Trouble::Invariant(28, t)) => {
            assert!(t.starts_with("I18: lend order 2 left the count"), "{t}")
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// 19 Dec, found by the stage 2 service's builder (its commit 5e0dd1d253): RULE H's TRIAL
/// IS THE VERY STEP THAT IS MADE. The vector `hold-cannot-cover-ahead` by typed figures (a
/// state made by hand: the band off, `config.noBooking`). Bob owes 10,022,473,504 quote
/// against 131,852,130 base and is inside his line; after carol's sale the pool as it
/// stands could not cover him in full. Step 11, dave's margin buy in that block: the cover
/// it causes (K1b) is the whole debt, which cannot be covered in full: no step, event 19
/// with 8,021,354,514, and dave's legs end before their first. Nothing is booked.
#[test]
fn the_trial_of_a_cover_made_ahead_is_the_step_that_is_made() {
    let name = "hold-cannot-cover-ahead";
    let v = file(name);
    let shorts = |o: &ex_model::Outcome| -> Vec<(u32, u32, u64)> {
        o.more
            .events
            .iter()
            .filter_map(|e| match e {
                ex_model::stage2::Event2::CoverShort {
                    market,
                    token,
                    short,
                    ..
                } => Some((*market, *token, *short)),
                _ => None,
            })
            .collect()
    };
    let bob = |m: &Model| {
        m.s2.positions
            .get(&("bob".to_string(), 1))
            .map_or((0, 0), |p| (p.held[0], m.debt(1, 1, p.ds[1])))
    };
    let before = at(name, 11, Faults::NONE);
    assert_eq!(bob(&before), (131_852_130, 10_022_473_504));
    assert!(outside_of(&before).is_empty());
    assert!(ex_model::check2::no_default_at(&before, true).is_err());
    let (m, o) = played(name, 11, Faults::NONE).expect("accepted");
    assert!(steps_of(&o).is_empty() && o.more.losses.is_empty());
    assert_eq!(shorts(&o), [(1, 2, 8_021_354_514)]);
    let take = o.more.take.expect("a take");
    assert_eq!((take.stopped, take.borrowed, take.covers), (2, 0, 0));
    assert!(o.transfers.is_empty());
    assert_eq!(bob(&m), (131_852_130, 10_022_473_504));
    // Bob is inside as the state stands: rule 14 finds nothing, and a buy that leaves him
    // inside is taken.
    assert_eq!(
        played(name, 12, Faults::NONE).unwrap_err(),
        "nothing to cover"
    );
    let (_, o) = played(name, 13, Faults::NONE).expect("accepted");
    let take = o.more.take.expect("a take");
    assert!(take.stopped == 0 && take.borrowed > 0 && shorts(&o).is_empty());
    // PLANTED (TrialWithoutAction): the trial as it was until 19 Dec. Its amount is
    // searched without dave's legs: bob is inside, so the least step, which can be covered
    // in full. The step then made is the whole debt: all of bob's base, and K6 books.
    let (m, o) = played(name, 11, Faults::one(Fault::TrialWithoutAction)).expect("accepted");
    assert_eq!(
        steps_of(&o),
        [("bob".to_string(), 131_588_953, 2_001_118_991, 131_588, 0)]
    );
    assert_eq!(o.more.losses, [(1, 1, 8_021_354_514, 0)]);
    assert!(shorts(&o).is_empty());
    assert_eq!(bob(&m), (0, 0));
    assert_eq!(o.more.take.expect("a take").stopped, 0);
    for fault in [Fault::TrialWithoutAction, Fault::ShortBooked] {
        match vector::write(&v, Faults::one(fault)) {
            Err(vector::Trouble::Invariant(11, t)) => assert_eq!(
                t,
                "H: under the service's rule nothing is booked, and K6 booked a loss of 8021354514 of token 1 of market 1"
            ),
            other => panic!("{fault:?}: {:?}", other.map(|_| ())),
        }
    }
}

/// Run 5, the tie that keeps "no default" (I16; actions-2.md rule 21, the run 5 line), by typed
/// figures, and rule 21 under candidate (D).
#[test]
fn the_tie_that_keeps_no_default() {
    use ex_model::params::MarginParams;
    use ex_model::stage2::Action2;
    let d = MarginParams::default();
    // The defaults meet it with equality: 55,000 * 500,000 * 10 = 25,000 * 11 * 1,000,000.
    assert!(d.holds());
    assert!(!MarginParams {
        speed_ppm: 25_001,
        ..d
    }
    .holds());
    assert!(!MarginParams {
        debt_limit_ppm: 500_001,
        ..d
    }
    .holds());
    assert!(!MarginParams {
        maintenance_margin_ppm: 1_054_999,
        ..d
    }
    .holds());
    // The band off: only where nothing can be borrowed.
    assert!(!MarginParams { speed_ppm: 0, ..d }.holds());
    assert!(MarginParams {
        speed_ppm: 0,
        debt_limit_ppm: 0,
        ..d
    }
    .holds());
    // One clock step's interest at the ceiling: 5,000,000 * 34,689 * 10 <= 55,000 * 31,536,000 < 5,000,000 * 34,690 * 10.
    // (Line (3) by itself: beside the default band line (4) leaves it no slack, below.)
    let floor_off = Faults::one(Fault::LeastUnderFloor);
    assert!(MarginParams {
        accrue_max: 34_689,
        ..d
    }
    .holds_but(floor_off));
    assert!(!MarginParams {
        accrue_max: 34_690,
        ..d
    }
    .holds_but(floor_off));
    // Line (4) (the coordinator's 21:00 decision, point 5), the floor of the least position:
    // slack 55,000 - 50,000 - 571 = 4,429 ppm; a cover step loses at most 4 * 8 + 5 = 37
    // atoms to rounding; ceil(37,000,000 / 4,429) = 8,355.
    assert_eq!(d.rounding_slack_ppm(), 4_429);
    assert_eq!(d.least_position_floor(), Some(8_355));
    assert!(MarginParams {
        min_position: 8_355,
        ..d
    }
    .holds());
    assert!(!MarginParams {
        min_position: 8_354,
        ..d
    }
    .holds());
    // 32 levels a step: 133 atoms, ceil(133,000,000 / 4,429) = 30,030.
    let deep = MarginParams {
        cover_levels_max: 32,
        ..d
    };
    assert_eq!(deep.least_position_floor(), Some(30_030));
    assert!(!deep.holds());
    // Where nothing can be borrowed no least is asked.
    assert_eq!(
        MarginParams {
            debt_limit_ppm: 0,
            ..d
        }
        .least_position_floor(),
        Some(0)
    );
    // Lines (2) and (3) at equality together leave no slack: no least is enough.
    let edge = MarginParams {
        accrue_max: 34_689,
        min_position: u32::MAX,
        ..d
    };
    assert_eq!(
        (edge.rounding_slack_ppm(), edge.least_position_floor()),
        (0, None)
    );
    assert!(!edge.holds());
    assert!(MarginParams {
        speed_ppm: 20_000,
        ..edge
    }
    .holds());
    // Rule 21 (run 5, the tie adopted): a band of 5% beside the default cushion is
    // `bad params` (planted `CushionNotTied`: taken).
    let wide = Action::Two(Action2::SetParams {
        market: 0,
        params: MarginParams {
            speed_ppm: 50_000,
            ..d
        },
    });
    let mut held = at("notice-whole", 0, Faults::NONE);
    assert_eq!(held.step(2_000, "ex", &wide).unwrap_err(), "bad params");
    // (Line (4) refuses it as well: a band of 5% leaves no slack; planted off beside it.)
    held.faults = Faults::one(Fault::CushionNotTied);
    assert_eq!(held.step(2_000, "ex", &wide).unwrap_err(), "bad params");
    held.faults = Faults::one(Fault::CushionNotTied).with(Fault::LeastUnderFloor);
    assert!(held.step(2_000, "ex", &wide).is_ok());
}

/// Run 5, I16 in the vector runner: `ex-vec check` holds "no default" after every step of a
/// vector whose parameters keep the tie. Seen red: with the slice of the exit queue held only
/// to what is lent (`SliceIgnoresDebtLimit`, the rule before the coordinator's 22:30 decision,
/// C) the tenth step of `lend-earn-pool-short` leaves a position the clock's K1 cannot cover
/// in full: K6 books a loss. (Until the 22:30 decision, A, the red here was a notice that
/// does not thin; that vector went with the thinning, C of 21:50.)
#[test]
fn the_vector_runner_holds_no_default() {
    let v = file("lend-earn-pool-short");
    assert!(vector::write(&v, Faults::NONE).is_ok());
    // (19 Dec, ruling C: I16's cut is the slice's second guard; the rule before is both off.)
    let before = Faults::one(Fault::SliceIgnoresDebtLimit).with(Fault::SliceUnaskedI16);
    println!(
        "the rule before: {:?}",
        vector::write(&v, before).map(|_| ())
    );
    match vector::write(&v, before) {
        Err(vector::Trouble::Invariant(10, t)) => assert!(
            t.starts_with("I16, no default: K6 booked a loss of 27109207 of token 1 of market 1"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // (Until G of 22:30 this test's second red was a notice that does not thin, in
    // `notice-thins`. Run 5, C of 21:50: the thinning went; a noticed order counted less
    // than whole is `NoticeCountedLess`, red in `the_noticed_order_counts_whole_until_it_has_left`.)
    // A vector whose parameters do not keep the tie is not held to it: `loss-pot-then-reserve`
    // (the band off beside a debt limit, put into the state by hand: `config.byHand`) books
    // K6's loss and is checked for everything else.
    assert!(vector::write(&file("loss-pot-then-reserve"), Faults::NONE).is_ok());
}

/// Run 5, the coordinator's 22:30 decision, C. The finding it answers: rule 18's slice of the
/// exit queue took the reserve down to what is lent and no further (I8), and "no default"
/// asks more: with the reserve at what is lent the step's interest left a position that
/// could not be covered in full, under parameters that keep rule 21's tie. The slice now
/// keeps what is lent within the debt limit, and the vector `lend-earn-pool-short` holds
/// "no default" at every step with no mark. With the rule before planted the runner fails
/// it, at the step and with the figures of the finding's kind.
#[test]
fn an_exit_slice_no_longer_leaves_a_position_short() {
    let v = file("lend-earn-pool-short");
    assert!(v.get("noDefaultWaits").is_none());
    assert!(vector::write(&v, Faults::NONE).is_ok());
    // The rule before, planted: `the_vector_runner_holds_no_default` has the step and the loss.
    // (19 Dec, ruling C: the slice has TWO guards now, its debt limit and I16's cut, and here
    // either alone keeps "no default"; the rule before is both planted off.)
    let before = Faults::one(Fault::SliceIgnoresDebtLimit).with(Fault::SliceUnaskedI16);
    assert!(vector::write(&v, before).is_err());
    assert!(vector::write(&v, Faults::one(Fault::SliceIgnoresDebtLimit)).is_ok());
    assert!(vector::write(&v, Faults::one(Fault::SliceUnaskedI16)).is_ok());
}

/// K1c (run 5, the coordinator's 22:30 decision, A, and 19 Dec 01:20: THE CLOCK'S K1 COVERS
/// THE WEAKEST WHOEVER OWNS IT), the vector `clock-covers` by typed figures. The hour's
/// interest of 501,086,551 at 50,000 ppm a year with 18,572,655,000,000 carried:
/// floor((501,086,551 * 50,000 * 3,600 + 18,572,655,000,000) / (31,536,000 * 1,000,000)) =
/// 2,860. It is bob's OWN poke, and K1 covers him: he sells 226,291 base (K3's least amount,
/// the model's search) for 22,561,873 quote, fee 227, penalty 226, of which the reward 113
/// comes back to his own spot row: his margin row is 226,291 + 227 + 226 = 226,744 lighter
/// and what he owes falls by 22,561,872 to 478,527,539. Six seconds later carol's poke: the
/// interest has put him outside again and K1 covers him again (100,171 base, reward 50 to
/// carol).
/// THE RULE BEFORE, planted (`ClockPassesOwn`): K1 passes over him in his own poke. Six
/// seconds later, at 47,500 ppm with 21,191,835,000,000 carried: floor((501,089,411 * 47,500
/// * 6 + 21,191,835,000,000) / 31,536,000,000,000) = 5, and carol's poke is followed by K1:
/// bob sells 226,637 base and pays carol 113; what he owes falls by 22,562,470.
#[test]
fn a_poke_covers_after_the_interest() {
    let debt = |m: &Model| m.s2.markets[&1].debt[1].sd;
    let bob = |m: &Model| m.s2.positions[&("bob".to_string(), 1)].clone();
    let spot = |m: &Model| {
        m.ledger
            .balance(&ex_model::Address::spot("bob"), m.markets[&1].base)
    };
    // The rule: his own poke covers him, and the reward is his.
    let before = at("clock-covers", 8, Faults::NONE);
    assert_eq!(bob(&before).held[0], 5_349_956);
    let own = at("clock-covers", 9, Faults::NONE);
    assert_eq!(debt(&own), 501_086_551 + 2_860 - 22_561_872);
    assert_eq!(debt(&own), 478_527_539);
    assert_eq!(bob(&own).held[0], 5_349_956 - 226_291 - 227 - 226);
    assert_eq!(spot(&own), spot(&before) + 113);
    assert!(own.inside_position(1, &bob(&own)));
    let again = at("clock-covers", 11, Faults::NONE);
    assert_eq!(bob(&again).held[0], 5_123_212 - 100_171 - 101 - 100);
    assert_eq!(spot(&again), spot(&own));
    // PLANTED (ClockPassesOwn), the rule before 19 Dec 01:20, by its typed figures.
    let passes = Faults::one(Fault::ClockPassesOwn);
    let own = at("clock-covers", 9, passes);
    assert_eq!(debt(&own), 501_086_551 + 2_860);
    assert_eq!(bob(&own).held[0], 5_349_956);
    assert!(!own.inside_position(1, &bob(&own)));
    // Carol's poke in the same block: no clock step, nothing.
    let same = at("clock-covers", 10, passes);
    assert_eq!((debt(&same), bob(&same).held[0]), (501_089_411, 5_349_956));
    let covered = at("clock-covers", 11, passes);
    assert_eq!(bob(&covered).held[0], 5_349_956 - 226_637 - 113);
    assert_eq!(debt(&covered), 501_089_411 + 5 - 22_562_470);
    assert!(covered.inside_position(1, &bob(&covered)));
    assert_eq!(spot(&covered), spot(&before));
    // PLANTED (ClockNoCover): the poke charges and sends nothing; bob stays outside.
    let old = at("clock-covers", 11, Faults::one(Fault::ClockNoCover));
    assert_eq!((debt(&old), bob(&old).held[0]), (501_089_416, 5_349_956));
    assert!(!old.inside_position(1, &bob(&old)));
}

/// C4's bound (run 5, the coordinator's 22:30 decision, B), the vector `interest-bound` by
/// typed figures. SINCE K1 TAKES TURNS (the coordinator's decision on K1's order, 19 Dec) a
/// short does not wait behind one long any more: the crowd is five shorts at their line
/// (bob the last of them by 1,000 atoms) and carol's long, one cover step an action. The odd
/// pokes cover a short (hank, erin, frank, gail: steps 36, 38, 40, 42), the even ones carol;
/// bob has had no step when the eighth comes (step 43). Before it: `SD` 13,970,690 base, `DS`
/// 34,514,229,765,866,189, of which bob's 8,598,524,526,592,000 with 370,412,600 quote;
/// the reference reserves 1,005,254,408 and 99,477,305,554; no lend level; `FF0` = 1,000,000 +
/// 1,000 + 1,000. C4 in full (13,970,690 * 2,592,000 / 31,536,000 and the carry of the
/// steps before): 1,148,276. Bob can be covered in full with `j` more charged when
/// `z = 1,005,254,408 - (SD + j) > 0` and
/// `370,412,600 * z^2 * 1,000,000 >= ceil(ds * (SD + j) / DS) * KR * 1,002,000`:
/// true at 592,900, false at 592,901: I16's own test. THE BOUND ASKS A LITTLE MORE
/// (the coordinator's 19 Dec 01:20 decision, shape (a)): `ceil(FF0 / (min_position - 1))`
/// = ceil(1,002,000 / 9,999) = 101 ppm, so 1,002,101 in place of 1,002,000: true at
/// 591,475, false at 591,476. The step charges 591,475: 1,425 less than I16's own test
/// would let through (0.24% of that step's charge), the lenders' cost of the rounding of
/// the positions beside the weakest.
#[test]
fn interest_stops_at_what_the_weakest_can_pay() {
    let (rr0, rr1) = (1_005_254_408u128, 99_477_305_554u128);
    let (sd, total, ds, c) = (
        13_970_690u128,
        34_514_229_765_866_189u128,
        8_598_524_526_592_000u128,
        370_412_600u128,
    );
    let before = at("interest-bound", 43, Faults::NONE);
    let (mk, m2) = (&before.markets[&1], &before.s2.markets[&1]);
    let bob = &before.s2.positions[&("bob".to_string(), 1)];
    assert_eq!(
        before.s2.reference_reserves(1, mk.x, mk.y),
        [rr0 as u64, rr1 as u64]
    );
    assert_eq!((m2.debt[0].sd as u128, m2.debt[0].ds), (sd, total));
    assert_eq!((bob.ds[0], bob.held[1] as u128), (ds, c));
    // G: the market makes one cover step an action; K1's turn is quote's at this poke, and
    // the four steps that covered base went to the four shorts weaker than bob.
    assert_eq!((m2.params.covers_per_action, m2.cover_turn), (1, 1));
    assert!(!before.inside_position(1, bob));
    let can = |j: u128, ff0: u128| {
        let s = sd + j;
        let d = (ds * s).div_ceil(total);
        let z = rr0 - s;
        c * z * z * 1_000_000 >= d * (rr0 * rr1) * ff0
    };
    assert!(can(592_900, 1_002_000) && !can(592_901, 1_002_000));
    assert!(can(591_475, 1_002_101) && !can(591_476, 1_002_101));
    assert!(!can(1_148_276, 1_002_000));
    let debt =
        |step: usize, faults: Faults| at("interest-bound", step, faults).s2.markets[&1].debt[0].sd;
    assert_eq!(debt(44, Faults::NONE), 13_970_690 + 591_475);
    // PLANTED (InterestBoundExact): I16's own test, nothing more: 592,900, and the
    // checker, which works the bound out apart from the engine, names the step (I7).
    assert_eq!(
        debt(44, Faults::one(Fault::InterestBoundExact)),
        13_970_690 + 592_900
    );
    match vector::write(
        &file("interest-bound"),
        Faults::one(Fault::InterestBoundExact),
    ) {
        Err(vector::Trouble::Invariant(43, t)) => assert_eq!(
            t,
            "I7: market 1 token 0: SD went from 13970690 to 14563590; interest 591475, borrowed 0, repaid at most 0"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // The ninth poke: the eighth's cover of carol moved the reserves, and the bound lets
    // 25,477 through (the hand's test at the reserves of that step); what was not charged
    // is not carried. The turn is base's and bob is the weakest: this step's one cover is
    // his at last (3,525,785 base raised, of which the debt falls by 3,525,784).
    let ninth = at("interest-bound", 44, Faults::NONE);
    let (rr0, rr1) = (1_006_146_119u128, 99_389_142_406u128);
    assert_eq!(
        ninth
            .s2
            .reference_reserves(1, ninth.markets[&1].x, ninth.markets[&1].y),
        [rr0 as u64, rr1 as u64]
    );
    assert_eq!(ninth.s2.markets[&1].cover_turn, 0);
    let can9 = |j: u128| {
        let s = 14_562_165 + j;
        let z = rr0 - s;
        c * z * z * 1_000_000 >= (ds * s).div_ceil(total) * (rr0 * rr1) * 1_002_101
    };
    assert!(can9(25_477) && !can9(25_478));
    assert_eq!(debt(45, Faults::NONE), 14_562_165 + 25_477 - 3_525_784);
    let covered = at("interest-bound", 45, Faults::NONE);
    let bob = &covered.s2.positions[&("bob".to_string(), 1)];
    assert_eq!(bob.held[1], 20_204_665);
    assert!(covered.inside_position(1, bob));
    // `ex` sets `coversPerAction` to 2 in the block of the ninth poke (no clock step). Then
    // carol's poke: K1 has two steps and takes one of each token, carol's and hank's.
    assert_eq!(debt(46, Faults::NONE), 11_061_858);
    assert_eq!(debt(47, Faults::NONE), 8_406_304);
    // PLANTED (InterestBoundOff): in full, and bob cannot be covered in full. The checker
    // works the bound out apart from the engine (I7) and names the step.
    match vector::write(
        &file("interest-bound"),
        Faults::one(Fault::InterestBoundOff),
    ) {
        Err(vector::Trouble::Invariant(43, t)) => assert_eq!(
            t,
            "I7: market 1 token 0: SD went from 13970690 to 15118966; interest 591475, borrowed 0, repaid at most 0"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert_eq!(
        debt(44, Faults::one(Fault::InterestBoundOff)),
        13_970_690 + 1_148_276
    );
    assert!(ex_model::check2::no_default(&at(
        "interest-bound",
        44,
        Faults::one(Fault::InterestBoundOff)
    ))
    .is_err());
    // PLANTED (InterestBoundOther): read from dave, who has more than twice the collateral: in full.
    assert_eq!(
        debt(44, Faults::one(Fault::InterestBoundOther)),
        13_970_690 + 1_148_276
    );
    // PLANTED (InterestBoundAtLine): the five shorts stand at their line when the first
    // thirty-day poke comes (step 36), and its interest (1,028,543 in full; hank's cover
    // then repays 360,735) is cut to what keeps the weakest inside it.
    assert_eq!(debt(37, Faults::NONE), 12_513_934 + 1_028_543 - 360_735);
    assert!(debt(37, Faults::one(Fault::InterestBoundAtLine)) < 12_513_934 + 1_028_543 - 360_735);
}

/// The slice and the debt limit (run 5, the coordinator's 22:30 decision, C), the vector
/// `exit-queue-debt-limit` by typed figures. At the first slice `SD` is 501,087,027 quote and
/// the limit 1%: the quote reserve may fall to 100 * 501,087,027 = 50,108,702,700. A slice
/// that retires `n` of `T` shares takes `floor(R * n / T)` of each reserve. Of T =
/// 1,000,000,000 and Y = 100,062,480,414: n = 499,225,858 leaves 50,108,702,776; one share
/// more would leave 50,108,702,676, under the bound. After bob's repayment `SD` is
/// 201,087,221 at the second slice, the bound 20,108,722,100: of T = 500,774,142 and Y =
/// 50,108,702,776, n = 299,812,482 leaves 20,108,722,168 and one more 20,108,722,068.
#[test]
fn a_slice_keeps_what_is_lent_within_the_debt_limit() {
    let left = |y: u128, n: u128, t: u128| y - y * n / t;
    assert_eq!(
        left(100_062_480_414, 499_225_858, 1_000_000_000),
        50_108_702_776
    );
    assert_eq!(
        left(100_062_480_414, 499_225_859, 1_000_000_000),
        50_108_702_676
    );
    assert_eq!(
        left(50_108_702_776, 299_812_482, 500_774_142),
        20_108_722_168
    );
    assert_eq!(
        left(50_108_702_776, 299_812_483, 500_774_142),
        20_108_722_068
    );
    let figures = |step: usize, faults: Faults| {
        let m = at("exit-queue-debt-limit", step, faults);
        let (mk, m2) = (&m.markets[&1], &m.s2.markets[&1]);
        (mk.y, mk.t, m2.queue.waiting() as u64, m2.debt[1].sd)
    };
    // RE-PINNED WITH RULING C (3), ONE READING OF THE DEBT LIMIT: 1% of the reserve ABOVE ITS
    // FLOOR: `501,087,027 * 100 <= Y - 2,048` asks Y at least 50,108,704,748; the slice stops
    // 20 shares sooner, at 50,108,704,777 (before: 50,108,702,776, the limit of the whole
    // reserve; planted `DebtLimitOfReserve`).
    assert_eq!(
        figures(8, Faults::one(Fault::DebtLimitOfReserve)),
        (50_108_702_776, 500_774_142, 499_774_142, 501_087_027)
    );
    assert_eq!(
        figures(8, Faults::NONE),
        (50_108_704_777, 500_774_162, 499_774_162, 501_087_027)
    );
    assert_eq!(
        figures(11, Faults::NONE),
        (20_108_724_169, 200_961_680, 199_961_680, 201_087_221)
    );
    // Bob has paid everything back: the last slice retires what waited.
    assert_eq!(figures(13, Faults::NONE).2, 0);
    // PLANTED (SliceIgnoresDebtLimit): the rule before, down to what is lent: 994,992,258
    // shares go at once, the quote reserve stands at 501,087,086 beside 501,087,027 lent, and
    // the cover that follows in the same step cannot pay it: K6 books 125,546,338.
    // (19 Dec, ruling C: that was the rule before with I16's cut not yet built; it is both
    // of the slice's guards planted off.)
    let before = Faults::one(Fault::SliceIgnoresDebtLimit).with(Fault::SliceUnaskedI16);
    println!(
        "both off: {:?}",
        vector::write(&file("exit-queue-debt-limit"), before).map(|_| ())
    );
    match vector::write(&file("exit-queue-debt-limit"), before) {
        Err(vector::Trouble::Invariant(7, t)) => assert!(
            t.starts_with("I16, no default: K6 booked a loss of 125545214 of token 1 of market 1"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // THE SLICE'S OWN DEBT LIMIT, WHERE IT BINDS BEFORE I16'S CUT (19 Dec, the coordinator's
    // point 5): this market's limit of 1%, set by its owner's `setParams`. With the limit
    // planted off the slice is cut by I16 alone: "no default" still holds (the runner passes
    // every step), and the slice of step 8 goes far past the limit: the plant is pinned by
    // the figures.
    assert!(vector::write(
        &file("exit-queue-debt-limit"),
        Faults::one(Fault::SliceIgnoresDebtLimit)
    )
    .is_ok());
    println!(
        "the limit off: {:?}",
        figures(8, Faults::one(Fault::SliceIgnoresDebtLimit))
    );
    // As built the step leaves 50,108,704,777 quote beside 501,087,027 lent; planted, I16's
    // cut lets it go to 1,149,995,670, and the cover that follows the slice (K1c) repays
    // 38,688,360 of what is lent.
    assert_eq!(
        figures(8, Faults::one(Fault::SliceIgnoresDebtLimit)),
        (1_149_995_670, 11_879_418, 10_879_418, 462_398_667)
    );
}

/// 7L's `pool is lent out`, REACHED BY PLAY (19 Dec, a finding on the coordinator's decision
/// on the three from the service, 3): the vector `lend-earn-pool-lent-out`. A lender's
/// interest is paid in tokens out of the POOL row, while the interest the borrowers were
/// charged is not there before they repay. I1': the row holds `R + F + OWED + EXITDUE - SD`
/// of a token, so it holds all it owes its lenders and its leavers exactly while
/// `SD <= R + F`. A borrow and a slice keep `SD` within the debt limit of `R`; interest does
/// not: C4's bound asks only that the weakest can be covered in full, and W's levels count
/// in that. Dave's two lend bids are twelve times the pool that alice's exit left, C4's
/// split gives them most of each thirty days' interest, and after the third clock step `SD`
/// is 3,493,328,679 beside `R + F` of 3,049,741,866: the row is 443,586,813 short of what
/// it owes. It pays the first claim (order 2: 843,675,964); the `claim` for order 1 is
/// refused, and so it is after bob repaid 400,000,000; after 50,000,000 more it is paid.
/// (Planted, `InterestPoolUnchecked`: not asked, and the transfer fails in the ledger.)
/// (Until the due figure of 19 Dec the order's `cancel` and `cancelAll` were refused alike;
/// they leave now, the interest owed: the vectors `due-lender-leaves` and
/// `due-lender-leaves-all`.)
#[test]
fn the_pool_row_short_of_interest() {
    let v = file("lend-earn-pool-lent-out");
    let step = &v["steps"][15];
    assert_eq!(
        (step["sender"].as_str(), step["action"].as_str()),
        (Some("dave"), Some("claim"))
    );
    assert_eq!(step["expect"]["refused"].as_str(), Some("pool is lent out"));
    let claim = vector::action("claim", &step["args"]).unwrap();
    let time = step["time"].as_u64().unwrap() as u32;
    let row = |m: &Model| m.ledger.balance(&ex_model::Address::pool(1), 2);
    let short = at("lend-earn-pool-lent-out", 15, Faults::NONE);
    let (mk, d) = (&short.markets[&1], &short.s2.markets[&1].debt[1]);
    assert_eq!(
        (mk.y, mk.fy, d.sd),
        (2_487_291_301, 562_452_665, 3_493_328_679)
    );
    // (Order 2's interest has been paid: 1,687,351,929 were owed before it.)
    assert_eq!(d.owed, 843_675_965);
    // I1', and what the row lacks.
    assert_eq!(
        row(&short),
        mk.y + mk.fy + d.owed + d.exit_due - d.sd - d.lost
    );
    assert_eq!(d.sd - mk.y - mk.fy, 443_584_713);
    // The market keeps rule 21's tie, so "no default" (I16) is asserted after every step of
    // the vector: every position can be covered in full at this state too.
    assert!(ex_model::check2::tied(&short));
    // What step 19 pays him: the order's interest, an atom of rounding under `OWED`.
    let due = 843_675_964;
    assert_eq!(
        v["steps"][19]["expect"]["transfers"][0]["amount"].as_str(),
        Some("843675964")
    );
    assert!(row(&short) < due && row(&short) + 400_000_000 < due);
    assert!(row(&short) + 450_000_000 >= due);
    assert_eq!(
        short.step(time, "dave", &claim).unwrap_err(),
        "pool is lent out"
    );
    // The two repayments of the vector, either side of what the row lacks.
    for (n, paid) in [(17, false), (19, true)] {
        let m = at("lend-earn-pool-lent-out", n, Faults::NONE);
        assert_eq!(m.step(time, "dave", &claim).is_ok(), paid, "step {n}");
    }
    let mut unasked = short.clone();
    unasked.faults = Faults::one(Fault::InterestPoolUnchecked);
    let told = unasked.step(time, "dave", &claim).map(|_| ());
    println!("not asked: {told:?}");
    assert!(told.is_err() && told != Err("pool is lent out".to_string()));
}

/// 18b's `pool is lent out`, REACHED BY PLAY (19 Dec, the same finding): the vector
/// `exit-claim-pool-lent-out`, the same market with alice's exit paid by the queue and NOT
/// claimed. The row holds her 97,513,951,263 quote beside what it owes dave, and it pays
/// whoever asks first: dave's two claims of 843,675,757 are paid, and the row is then
/// 443,586,398 short of what the slices put aside for her: her `claimExit` is refused, and
/// after bob repaid 400,000,000; after 50,000,000 more it is paid. (Planted,
/// `ExitPoolUnchecked`: not asked, and the transfer fails in Tokens.)
#[test]
fn the_pool_row_short_of_a_leaver() {
    let v = file("exit-claim-pool-lent-out");
    let step = &v["steps"][15];
    assert_eq!(
        (step["sender"].as_str(), step["action"].as_str()),
        (Some("alice"), Some("claimExit"))
    );
    assert_eq!(step["expect"]["refused"].as_str(), Some("pool is lent out"));
    let claim = vector::action("claimExit", &step["args"]).unwrap();
    let time = step["time"].as_u64().unwrap() as u32;
    let row = |m: &Model| m.ledger.balance(&ex_model::Address::pool(1), 2);
    // Before dave's claim the row holds both; after it, less than her due.
    let both = at("exit-claim-pool-lent-out", 13, Faults::NONE);
    let d = &both.s2.markets[&1].debt[1];
    assert!(row(&both) >= d.exit_due && row(&both) < d.exit_due + d.owed);
    let short = at("exit-claim-pool-lent-out", 15, Faults::NONE);
    let (mk, d) = (&short.markets[&1], &short.s2.markets[&1].debt[1]);
    assert_eq!(d.owed, 2);
    assert_eq!(d.sd - mk.y - mk.fy - d.owed, 443_584_298);
    assert_eq!(d.exit_due - row(&short), 443_584_298);
    assert_eq!(
        short.step(time, "alice", &claim).unwrap_err(),
        "pool is lent out"
    );
    for (n, paid) in [(17, false), (19, true)] {
        let m = at("exit-claim-pool-lent-out", n, Faults::NONE);
        assert_eq!(m.step(time, "alice", &claim).is_ok(), paid, "step {n}");
    }
    let mut unasked = short.clone();
    unasked.faults = Faults::one(Fault::ExitPoolUnchecked);
    let told = unasked.step(time, "alice", &claim).map(|_| ());
    println!("not asked: {told:?}");
    assert!(told.is_err() && told != Err("pool is lent out".to_string()));
}

/// RULE 7b, what `cancelAll` reads (19 Dec, the coordinator's decision on the three from the
/// service, 1): the vector `lend-leave-bound`. STEP 141: dave has 65 orders in the market,
/// the first 64 lend bids that bob's position needs each, the 65th an ordinary bid.
/// `cancelAll` examines 64 and answers cancelled 0, more true; order 66 rests on. (Planted,
/// `CancelAllReadsOn`: it reads on, takes order 66 and answers 1, false; the step's check
/// names the order and its number among the sender's.) STEP 145: erin's first 64 are
/// ordinary and her lend order is the 65th: no clock step (the market's clock stays an hour
/// behind), 32 cancelled, more true. STEP 146: the lend order is among the 33 that are
/// left: the clock step is made here.
#[test]
fn cancel_all_reads_no_further_than_its_bound() {
    let v = file("lend-leave-bound");
    let play = |n: usize, who: &str, faults: Faults| {
        let step = &v["steps"][n];
        assert_eq!(
            (step["sender"].as_str(), step["action"].as_str()),
            (Some(who), Some("cancelAll"))
        );
        let mut m = at("lend-leave-bound", n, Faults::NONE);
        m.faults = faults;
        let act = vector::action("cancelAll", &step["args"]).unwrap();
        let (next, o) = m
            .step(step["time"].as_u64().unwrap() as u32, who, &act)
            .expect("cancelAll");
        let Answer::CancelAll(said) = o.result else {
            panic!("{:?}", o.result)
        };
        (next, (said.cancelled, said.more))
    };
    let before = at("lend-leave-bound", 141, Faults::NONE);
    let daves = before.orders.values().filter(|o| o.owner == "dave").count();
    assert_eq!(daves, 65);
    assert!((2..=65).all(|id| !before.free_order(id)) && before.free_order(66));
    let (m, said) = play(141, "dave", Faults::NONE);
    assert_eq!(said, (0, true));
    assert!(m.orders.contains_key(&66));
    let (past, said) = play(141, "dave", Faults::one(Fault::CancelAllReadsOn));
    assert_eq!(said, (1, false));
    assert!(!past.orders.contains_key(&66));
    match vector::write(&v, Faults::one(Fault::CancelAllReadsOn)) {
        Err(vector::Trouble::Invariant(141, t)) => assert!(
            t.starts_with("7b: cancelAll took order 66, number 65 of the sender's in the market"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // Erin: the clock step is decided within the 64.
    let clock = |m: &Model| m.s2.markets[&1].time;
    let before = at("lend-leave-bound", 145, Faults::NONE);
    let (m, said) = play(145, "erin", Faults::NONE);
    assert_eq!(said, (32, true));
    assert_eq!(clock(&m), clock(&before));
    let (past, _) = play(145, "erin", Faults::one(Fault::CancelAllReadsOn));
    assert_eq!(clock(&past), clock(&before) + 3_600);
    let (m, said) = play(146, "erin", Faults::NONE);
    assert_eq!(said, (32, true));
    assert_eq!(clock(&m), clock(&before) + 3_600);
    assert_eq!(play(147, "erin", Faults::NONE).1, (1, false));
}

/// K2a SPEAKS OF LENDABLE SHARES (19 Dec, the coordinator's decision on the three from the
/// service, 2: the words, `SL > 0`, are the rule; the model read the generation's lend
/// row): the vector `payback-lend-level-ended`. Alice's lend bid at 99 (order 2,
/// 1,980,000,000 quote) has stopped being lendable (rule 16b) and rests on in its open
/// generation, whose lend row stays with `SL = 0`: nobody's `B` counts it. STEP 26, thirty
/// days on: bob, carol and dave are outside their lines, the action's one cover step is
/// made, somebody is still outside, and bob's `payBack` sells 4,350,782 base: 4,105,162 to
/// the pool, down to the level's price, and the rest to the level, which pays 24,316,380
/// quote; all he owes is repaid, `stopped` 0. (Planted, `K2aByRow`, the reading before: the
/// sale ENDS at the level, `stopped` 2, the level is not touched and bob still owes.)
#[test]
fn a_sale_takes_a_level_no_longer_lendable() {
    let v = file("payback-lend-level-ended");
    let n = 26;
    let step = &v["steps"][n];
    assert_eq!(
        (step["sender"].as_str(), step["action"].as_str()),
        (Some("bob"), Some("payBack"))
    );
    let act = vector::action("payBack", &step["args"]).unwrap();
    let time = step["time"].as_u64().unwrap() as u32;
    let before = at("payback-lend-level-ended", n, Faults::NONE);
    let rows: Vec<_> = before.s2.lend.iter().collect();
    assert_eq!(rows.len(), 1);
    let ((key, g), lg) = (*rows[0].0, rows[0].1);
    assert_eq!(lg.sl, 0);
    let level = |m: &Model| {
        let gen = &m.levels[&key].gens[&g];
        (gen.open, gen.r)
    };
    assert_eq!(level(&before), (true, 1_980_000_000));
    assert_eq!(before.s2.lend_orders[&2].sl, 0);
    let owes = |m: &Model| {
        m.s2.positions
            .get(&("bob".to_string(), 1))
            .map_or(0, |p| p.ds[1])
    };
    let outside = |m: &Model| {
        m.s2.weakest(1, 1, None)
            .is_some_and(|(_, p)| !m.inside_position(1, p))
    };
    let play = |faults: Faults| {
        let mut m = before.clone();
        m.faults = faults;
        let (next, o) = m.step(time, "bob", &act).expect("bob's payBack");
        let take = o.more.take.expect("a sale's result");
        (next, o.more.covers.len(), take.repaid, take.stopped)
    };
    let (m, covers, repaid, stopped) = play(Faults::NONE);
    assert_eq!((covers, repaid, stopped), (1, 432_394_171, 0));
    assert_eq!(level(&m), (true, 1_955_683_620));
    assert_eq!(owes(&m), 0);
    // Somebody is outside after the action's one cover step: K2a's condition stood.
    assert!(outside(&m));
    let (held, covers, repaid, stopped) = play(Faults::one(Fault::K2aByRow));
    println!("by the row: repaid {repaid}, stopped {stopped}");
    assert_eq!((covers, stopped), (1, 2));
    assert_eq!(level(&held), (true, 1_980_000_000));
    assert!(owes(&held) > 0 && repaid < 432_394_171);
}

/// K1b by typed figures (run 5; the coordinator's 21:00 decision, point 6, and his 19 Dec
/// 00:10 decision, (b)): the vector `ahead-borrow`. Since G of 22:30 (rule 21: every action
/// has a cover step) TWO positions stand at their lines, bob's and dave's, and carol's
/// margin buy of 200,000,000 base would leave both outside.
/// STEP 16, one cover step to the action's name (`coversPerAction` 1): bob's step is made
/// ahead (4,493,654 base sold for 447,913,082 quote, fee 4,494, penalty 4,493, reward 0);
/// the trial of her legs then leaves dave outside, no step is left, and her legs END before
/// their first: nothing is borrowed, and bob's cover stands (he keeps 901,569 base).
/// STEP 18, the default two steps. Before it: the pool 1,003,869,240 base and
/// 99,614,567,332 quote, the base pot 8,987; dave holds 5,404,632 base and owes 501,125,631
/// quote, inside his line. THE ONE STEP MADE AHEAD, at the state before her legs, of the
/// least amount after which her legs leave him inside: the search ends at a target of
/// 453,940,618 quote (453,940,617 fails: 4,595,544 base raise exactly that,
/// floor(99,614,567,332 * 4,595,544 / 1,008,464,784), one base atom less sold); the sale to
/// raise it sells 4,595,545 base to the pool for
/// floor(99,614,567,332 * 4,595,545 / (1,003,869,240 + 4,595,545)) = 453,940,716 quote; fee
/// ceil(4,595,545 * 1,000 / 1,000,000) = 4,596; penalty floor(4,595,545 * 1,000 /
/// 1,000,000) = 4,595. WHO IS PAID WHAT: dave's margin row pays 4,595,545 + 4,596 + 4,595 =
/// 4,604,736 base to the pool's row and keeps 799,896; the 453,940,716 repay his debt; the
/// fee and the WHOLE penalty are the base pot's, 9,191 more; carol, whose buy causes the
/// cover, is paid nothing (a cover not made ahead would pay its sender floor(4,595 *
/// 500,000 / 1,000,000) = 2,297).
#[test]
fn a_cover_made_ahead_pays_the_pot() {
    let v = file("ahead-borrow");
    let play_at = |n: usize, faults: Faults| {
        // The state before the step is the rules' own; the fault is planted for the step.
        let step = &v["steps"][n];
        let mut m = at("ahead-borrow", n, Faults::NONE);
        m.faults = faults;
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        m.step(step["time"].as_u64().unwrap() as u32, "carol", &act)
            .expect("carol's take")
    };
    let of = |m: &Model, who: &str| m.s2.positions[&(who.to_string(), 1)].clone();
    let carols = |m: &Model| m.ledger.balance(&ex_model::Address::spot("carol"), 1);
    let owed = |m: &Model| m.s2.markets[&1].debt[1].sd;
    // STEP 16: one step to the action's name, two positions its legs would leave outside.
    let before = at("ahead-borrow", 16, Faults::NONE);
    assert_eq!(before.s2.markets[&1].params.covers_per_action, 1);
    assert!(before.inside_position(1, &of(&before, "bob")));
    assert!(before.inside_position(1, &of(&before, "dave")));
    let (m, o) = play_at(16, Faults::NONE);
    assert_eq!(o.more.covers.len(), 1);
    let c = &o.more.covers[0];
    assert_eq!((c.account.as_str(), c.t), ("bob", 1));
    assert_eq!(
        (c.sold, c.raised, c.fee, c.penalty, c.reward),
        (4_493_654, 447_913_082, 4_494, 4_493, 0)
    );
    // Her legs ended before their first: carol borrowed nothing, and what is owed fell.
    let borrowed = |m: &Model| {
        m.s2.positions
            .get(&("carol".to_string(), 1))
            .map_or(0, |p| p.ds[1])
    };
    assert_eq!(borrowed(&m), 0);
    assert!(owed(&m) < owed(&before));
    assert_eq!(of(&m, "bob").held[0], 901_569);
    assert_eq!(of(&m, "dave"), of(&before, "dave"));
    assert!(m.inside_position(1, &of(&m, "dave")));
    // PLANTED (CausePastBound): her legs run although the trial leaves dave outside.
    let (past, o) = play_at(16, Faults::one(Fault::CausePastBound));
    assert_eq!(o.more.covers.len(), 1);
    assert!(borrowed(&past) > 0 && owed(&past) > owed(&before));
    assert!(!past.inside_position(1, &of(&past, "dave")));
    // STEP 18: the default two steps.
    let play = |faults: Faults| play_at(18, faults);
    let dave = |m: &Model| of(m, "dave");
    let before = at("ahead-borrow", 18, Faults::NONE);
    let mk = &before.markets[&1];
    assert_eq!((mk.x, mk.y, mk.fx), (1_003_869_240, 99_614_567_332, 8_987));
    assert_eq!(dave(&before).held[0], 5_404_632);
    assert_eq!(before.debt(1, 1, dave(&before).ds[1]), 501_125_631);
    assert!(before.inside_position(1, &dave(&before)));
    // The trial: her legs alone. PLANTED (NoCoverAhead): they run so, and dave is outside.
    let (alone, o) = play(Faults::one(Fault::NoCoverAhead));
    assert!(o.more.covers.is_empty());
    assert_eq!(dave(&alone).held[0], 5_404_632);
    assert!(!alone.inside_position(1, &dave(&alone)));
    // The rule: one step ahead, of the least amount, the penalty whole to the pot.
    let (m, o) = play(Faults::NONE);
    assert_eq!(o.more.covers.len(), 1);
    let c = &o.more.covers[0];
    assert_eq!((c.account.as_str(), c.t), ("dave", 1));
    assert_eq!(
        (c.target, c.sold, c.raised, c.fee, c.penalty, c.reward),
        (453_940_618, 4_595_545, 453_940_716, 4_596, 4_595, 0)
    );
    assert_eq!(dave(&m).held[0], 5_404_632 - 4_595_545 - 4_596 - 4_595);
    assert_eq!(dave(&m).held[0], 799_896);
    assert!(m.inside_position(1, &dave(&m)));
    assert_eq!(m.markets[&1].fx, 8_987 + 4_596 + 4_595);
    assert_eq!(carols(&m), carols(&before));
    // The least: PLANTED (CoverOneShort): the amount before it, one base atom less sold,
    // does not do: the trial still leaves him outside and a second step has to follow.
    let (_, o) = play(Faults::one(Fault::CoverOneShort));
    assert_eq!(
        (o.more.covers[0].target, o.more.covers[0].sold),
        (453_940_617, 4_595_544)
    );
    assert_eq!(o.more.covers.len(), 2);
    // PLANTED (AheadPaysSender): carol is paid half the penalty of the cover she causes.
    let (paid, o) = play(Faults::one(Fault::AheadPaysSender));
    assert_eq!(o.more.covers[0].reward, 2_297);
    assert_eq!(carols(&paid), carols(&before) + 2_297);
    assert_eq!(paid.markets[&1].fx, 18_178 - 2_297);
    // PLANTED (CoverAfterCause): the cover is made after her legs, at their prices: the
    // typed step does not come out, and its sender is paid.
    let (after, o) = play(Faults::one(Fault::CoverAfterCause));
    assert_eq!(o.more.covers.len(), 1);
    let c = &o.more.covers[0];
    assert_ne!((c.sold, c.raised), (4_595_545, 453_940_716));
    assert_ne!(dave(&after).held[0], 799_896);
    assert!(c.reward > 0);
}

/// I12's fee-pot equation in a leaver's step whose clock step covered (run 5, 19 Dec; the
/// checker passed such steps over). The vector `clock-covers` before its third poke: bob is
/// covered to the atom of his line (by his own poke, 19 Dec 01:20) and six seconds of interest
/// are due, which put him outside again. Alice, the pool's maker, asks to leave with 1,000,000
/// shares in that block instead: her action's clock step charges the interest and K1 covers
/// bob (K1c), she is paid the reward, and the checker holds the base pot to: before + the
/// cover's fee 101 + its penalty 100 - her reward 50.
/// PLANTED (PenaltyToReserve): the 50 left of the penalty go to the reserve: I12 says so.
#[test]
fn the_fee_pot_is_held_where_a_leavers_clock_step_covered() {
    let v = file("clock-covers");
    let time = v["steps"][11]["time"].as_u64().unwrap() as u32;
    let action = Action::ExitPool {
        market: 1,
        shares: 1_000_000,
        at_least: ex_model::Pair::default(),
    };
    let play = |faults: Faults| {
        let mut before = at("clock-covers", 10, Faults::NONE);
        before.faults = faults;
        let (after, out) = before
            .step(time, "alice", &action)
            .expect("alice's request");
        let said = check_invariants(&before, "alice", &action, &after, &out);
        (before, after, out, said)
    };
    let (before, after, out, said) = play(Faults::NONE);
    assert_eq!((out.more.covers.len(), out.more.clock.1), (1, 1));
    let c = &out.more.covers[0];
    assert_eq!((c.fee, c.penalty, c.reward), (101, 100, 50));
    assert_eq!(after.markets[&1].fx, before.markets[&1].fx + 101 + 100 - 50);
    assert_eq!(said, Ok(()));
    let (_, _, _, said) = play(Faults::one(Fault::PenaltyToReserve));
    let said = said.expect_err("the penalty in the reserve passed the checker");
    assert!(
        said.starts_with("I12: market 1 token 0: the fee pot went from"),
        "{said}"
    );
}

/// Section 6's row for the clock's K1 (K1c), counted to the transfer (run 5, 19 Dec; the
/// bound had not been seen red). The vector `cover-step-levels` (`coverLevelsMax` 1): erin's
/// `cover` a day later; her action's clock step charges and K1 covers bob in two steps
/// (`coversPerAction` 2), each of one level: 1 transfer from the level, 1 to PAID, 1 to the
/// pool's row and her reward: 4 a step, 8, the most two cover steps of one level that
/// raised no more than the debt may send.
/// PLANTED (RewardInTwo): each reward in two transfers, 10: I13 says so.
#[test]
fn the_clocks_cover_keeps_its_transfers_to_the_bound() {
    let v = file("cover-step-levels");
    let steps = v["steps"].as_array().unwrap();
    let i = steps.iter().position(|s| s["action"] == "cover").unwrap();
    let (time, sender) = (
        steps[i]["time"].as_u64().unwrap() as u32,
        steps[i]["sender"].as_str().unwrap(),
    );
    let action = vector::action("cover", &steps[i]["args"]).unwrap();
    let play = |faults: Faults| {
        let mut before = at("cover-step-levels", i, Faults::NONE);
        before.faults = faults;
        let (after, out) = before.step(time, sender, &action).expect("erin's cover");
        let said = check_invariants(&before, sender, &action, &after, &out);
        (out, said)
    };
    let (out, said) = play(Faults::NONE);
    assert_eq!(out.more.clock, (8, 2));
    assert_eq!(said, Ok(()));
    let (out, said) = play(Faults::one(Fault::RewardInTwo));
    assert_eq!(out.more.clock, (10, 2));
    let said = said.expect_err("one transfer too many passed the checker");
    assert!(
        said.starts_with("I13: the clock's K1 sent 10 transfers"),
        "{said}"
    );
}

/// Run 5, the coordinator's word on rule 15 (19 Dec): A REPAYMENT NEVER WEAKENS THE POSITION, by
/// typed figures, on the vector `payback-not-under-break-even` (the shape of the long run's seed
/// 155, step 1332: a pool leg the band cuts short, then resting bids; the trace's own state and
/// figures are pinned in tests/fuzz2.rs, `seed_155_step_1332_by_hand`).
///
/// Bob owes 501,086,550 quote against `C` = 5,369,071 base; the fee is 1,000 ppm. Dave's bids:
/// 96 (768 / 8), 93.375 (747 / 8), 93 (744 / 8). The seconds since have charged interest: when
/// the sale of step 11 begins he owes 501,086,554, at step 12 `D` = 501,086,555.
#[test]
fn a_repayment_sells_nothing_under_break_even() {
    use ex_model::vector::Trouble;
    let name = "payback-not-under-break-even";
    let v = run(name);
    let bob = |m: &Model| {
        let p = &m.s2.positions[&("bob".to_string(), 1)];
        (m.debt(1, 1, p.ds[1]), p.held[0])
    };
    // What he owes when a step's sale begins: the block's clock step first (a poke of carol's).
    let begins = |steps: usize, time: u32| {
        let mut m = state(name, steps);
        m.at_block(time);
        let poke = Action::Two(ex_model::stage2::Action2::Poke { market: 1 });
        bob(&m.step(time, "carol", &poke).unwrap().0)
    };
    assert_eq!(bob(&state(name, 7)), (501_086_550, 5_369_071));
    assert_eq!(begins(11, 1011), (501_086_554, 5_369_071));
    assert_eq!(begins(12, 1012), (501_086_555, 5_369_071));
    let (d, c) = (501_086_555u128, 5_369_071u128);
    // The price test, `P * C * 1,000,000 >= D * (1,000,000 + fee_ppm)`, with `P` in eighths:
    // 96:     768 * C * 1,000,000 = 4,123,446,528,000,000 >= 8 * D * 1,001,000 = 4,012,701,132,440,000.
    // 93.375: 747 * C * 1,000,000 = 4,010,696,037,000,000 <  4,012,701,132,440,000: NOT taken,
    //         though it is over the bare break-even: 747 * C = 4,010,696,037 >= 8 * D = 4,008,692,440.
    // 93:     744 * C = 3,994,588,824 < 4,008,692,440: under it.
    assert_eq!(768 * c * 1_000_000, 4_123_446_528_000_000);
    assert_eq!(8 * d * 1_001_000, 4_012_701_132_440_000);
    assert_eq!(747 * c * 1_000_000, 4_010_696_037_000_000);
    assert_eq!(
        (747 * c, 8 * d, 744 * c),
        (4_010_696_037, 4_008_692_440, 3_994_588_824)
    );
    // (1) One atom: 1 base raises 97 quote and its fee is 1 base. `(C - 2) * D >= C * (D - 97)`
    // asks 97 * C = 520,799,887 >= 2 * 501,086,554 = 1,002,173,108. It does not hold: nothing is sold.
    // ACCEPTED all the same (the coordinator's readings at rule 15, 19 Dec): nothing traded,
    // `stopped` 4, his own break-even.
    assert_eq!((97 * c, 2 * 501_086_554u128), (520_799_887, 1_002_173_108));
    assert!(expect(&v, 11)["refused"].is_null());
    assert_eq!(
        ["base", "quote", "fee", "levels", "repaid", "stopped"].map(|k| num(&result(&v, 11)[k])),
        [0, 0, 0, 0, 0, 4]
    );
    // (2) Everything: the pool leg the band lets (106,485 base for 10,381,239), the bid at 96
    // whole (200,000 base for 19,200,000 = 200,000 * 96); fee ceil(106,485 / 1,000) + 200 = 307.
    let take = |v: &serde_json::Value, step: usize| {
        let r = result(v, step);
        ["base", "quote", "fee", "levels", "repaid", "stopped"].map(|k| num(&r[k]))
    };
    assert_eq!(
        (106_485 + 200_000, 10_381_239 + 19_200_000),
        (306_485, 29_581_239)
    );
    assert_eq!(take(&v, 12), [306_485, 29_581_239, 307, 1, 29_581_239, 3]);
    // He owes 501,086,555 - 29,581,239 = 471,505,316, and one atom of M2's rounding: 471,505,317,
    // against 5,369,071 - 306,485 - 307 = 5,062,279. `C' * D` = 5,062,279 * 501,086,555 =
    // 2,536,639,944,558,845 >= `C * D'` = 5,369,071 * 471,505,317 = 2,531,545,523,850,507.
    assert_eq!(bob(&state(name, 13)), (471_505_317, 5_062_279));
    assert_eq!(5_062_279 * d, 2_536_639_944_558_845);
    assert_eq!(c * 471_505_317, 2_531_545_523_850_507);
    // (3) Again, in the same block: 747 * 5,062,279 * 1,000,000 = 3,781,522,413,000,000 >=
    // 8 * 471,505,317 * 1,001,000 = 3,775,814,578,536,000: the bid at 93.375 is over his
    // break-even now and is filled whole, 500,000 base for 46,687,500; the bid at 93 is not:
    // 744 * 5,062,279 * 1,000,000 = 3,766,335,576,000,000.
    assert_eq!(begins(13, 1012), (471_505_317, 5_062_279));
    assert_eq!(747u128 * 5_062_279 * 1_000_000, 3_781_522_413_000_000);
    assert_eq!(8u128 * 471_505_317 * 1_001_000, 3_775_814_578_536_000);
    assert_eq!(744u128 * 5_062_279 * 1_000_000, 3_766_335_576_000_000);
    assert_eq!(take(&v, 13), [500_000, 46_687_500, 500, 1, 46_687_500, 3]);
    assert_eq!(bob(&state(name, 14)), (424_817_818, 4_561_779));

    // PLANTED, each seen red on this vector.
    // The rule before (any price). The one atom of (1) is sold, and the checker names it.
    match vector::write(&file(name), Faults::one(Fault::RepayAnyPrice)) {
        Err(Trouble::Invariant(11, t)) => assert!(
            t.starts_with("rule 15: a repayment left its sender weaker: bob in market 1, token 1: collateral 5369071 -> 5369069"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // And in (2) all three bids are taken: he owes 145,817,819 against 1,558,778, WEAKER:
    // 1,558,778 * 501,086,555 = 781,082,698,029,790 < 5,369,071 * 145,817,819 = 782,906,223,276,149.
    let any = at(name, 13, Faults::one(Fault::RepayAnyPrice));
    assert_eq!(bob(&any), (145_817_819, 1_558_778));
    assert_eq!(1_558_778 * d, 781_082_698_029_790);
    assert_eq!(c * 145_817_819, 782_906_223_276_149);
    // The break-even without the fee: the bid at 93.375 is taken in (2) already.
    let bare = at(name, 13, Faults::one(Fault::EvenWithoutFee));
    assert_eq!(bob(&bare), (424_817_817, 4_561_779));
    // The exact test not asked: the one atom is sold, two atoms of collateral for 97 of debt.
    let dust = at(name, 12, Faults::one(Fault::EvenGuardOff));
    assert_eq!(bob(&dust), (501_086_458, 5_369_069));
    // THE READINGS OF 19 DEC, planted. Nothing sold refused (the rule before): (1) is
    // `nothing done`.
    let was = vector::write(&file(name), Faults::one(Fault::NothingSoldRefused)).unwrap();
    assert_eq!(refused(&was, 11), "nothing done");
    // The own break-even without its code: (1) says `stopped` 0.
    let mute = vector::write(&file(name), Faults::one(Fault::EvenCodeOff)).unwrap();
    assert_eq!(num(&result(&mute, 11)["stopped"]), 0);
    // WHERE BOTH BOUND THE SAME SALE, (2): the band left pool trade undone AND the bid at
    // 93.375 is under his break-even: 3 is said, the band's. Planted (4 before 3): 4.
    assert_eq!(take(&v, 12)[5], 3);
    let first = vector::write(&file(name), Faults::one(Fault::EvenCodeFirst)).unwrap();
    assert_eq!(num(&result(&first, 12)["stopped"]), 4);
}

/// Rule 15's bound on a POOL leg, to the atom, on a state SET BY HAND (no action makes it: the
/// rules cover a position long before the pool is this near its break-even). The state of
/// `payback-not-under-break-even` before dave's bids, with the band taken off and the pool's
/// reserves set to `X` = 1,000,000,000 base and `Y` = 93,600,000,000 quote (93.6) by hand. Bob
/// owes `D` = 501,086,555 against `C` = 5,369,071: break-even with the fee 93.4216. He sends
/// `payBack(400,000,000)`.
///
/// The leg is the largest `dx` with `(Y - dy) * C * 1,000,000 >= (X + dx) * D * 1,001,000`:
/// `dx` = 953,918 pays `dy` = 89,201,633 and holds (502,066,115,699,107,057,000,000 >=
/// 502,066,115,034,856,862,490,000); one atom more pays 89,201,727 and does not
/// (502,066,115,194,414,383,000,000 < 502,066,115,536,444,504,045,000). Fee 954. He owes
/// 411,884,923 against 4,414,199 and is not weaker; `stopped` 4: his own break-even ended the
/// pool leg (the coordinator's readings at rule 15, 19 Dec; there is no band in this state).
#[test]
fn a_repayments_pool_leg_ends_at_break_even_to_the_atom() {
    use ex_model::stage2::Action2;
    let by_hand = |faults: Faults| {
        let mut m = at("payback-not-under-break-even", 8, Faults::NONE);
        m.s2.markets.get_mut(&1).unwrap().params.speed_ppm = 0;
        let pool = m.markets.get_mut(&1).unwrap();
        (pool.x, pool.y) = (1_000_000_000, 93_600_000_000);
        m.faults = faults;
        m.at_block(1012);
        let act = Action::Two(Action2::PayBack {
            market: 1,
            amount: 400_000_000,
            worst_price: ANY_SELL,
        });
        let (next, out) = m.step(1012, "bob", &act).unwrap();
        let p = &next.s2.positions[&("bob".to_string(), 1)];
        let weaker = ex_model::check2::never_weaker(&m, "bob", &act, &next, &out).is_err();
        (
            (next.markets[&1].x, next.markets[&1].y),
            (next.debt(1, 1, p.ds[1]), p.held[0]),
            out.more.take.unwrap().stopped,
            weaker,
        )
    };
    let (c, d) = (5_369_071u128, 501_086_555u128);
    let (x, y) = (1_000_000_000u128, 93_600_000_000u128);
    let dy = |dx: u128| y * dx / (x + dx);
    assert_eq!((dy(953_918), dy(953_919)), (89_201_633, 89_201_727));
    assert_eq!(
        (y - 89_201_633) * c * 1_000_000,
        502_066_115_699_107_057_000_000
    );
    assert_eq!(
        (x + 953_918) * d * 1_001_000,
        502_066_115_034_856_862_490_000
    );
    assert_eq!(
        (y - 89_201_727) * c * 1_000_000,
        502_066_115_194_414_383_000_000
    );
    assert_eq!(
        (x + 953_919) * d * 1_001_000,
        502_066_115_536_444_504_045_000
    );
    assert_eq!(
        by_hand(Faults::NONE),
        (
            (1_000_953_918, 93_510_798_367),
            (411_884_923, 4_414_199),
            4,
            false
        )
    );
    // PLANTED (EvenCodeOff): the same sale says 0.
    assert_eq!(by_hand(Faults::one(Fault::EvenCodeOff)).2, 0);
    // Not weaker: 4,414,199 * 501,086,555 = 2,211,895,769,994,445 >= 5,369,071 * 411,884,923.
    assert_eq!(4_414_199 * d, 2_211_895_769_994_445);
    assert_eq!(c * 411_884_923, 2_211_439_395_416_533);
    assert!(2_211_895_769_994_445u128 >= 2_211_439_395_416_533);
    // PLANTED. Without the fee the leg runs on to the bare break-even: 1,454,270 base.
    assert_eq!(
        by_hand(Faults::one(Fault::EvenWithoutFee)).0,
        (1_001_454_270, 93_464_077_996)
    );
    // The rule before: the leg raises all he asked, 4,291,846 base for 400,000,046, and he is
    // left weaker: 1,072,933 * 501,086,555 < 5,369,071 * 101,086,510.
    assert_eq!(
        by_hand(Faults::one(Fault::RepayAnyPrice)),
        (
            (1_004_291_846, 93_199_999_954),
            (101_086_510, 1_072_933),
            0,
            true
        )
    );
    assert!(537_632_300_715_815u128 < 542_740_649_332_210);
}

/// I17 (run 5, the coordinator's word on rule 15, thing 2): no action leaves its sender's
/// position weaker with no margin test passed after it. Seen red: `toSpot` with its line
/// planted off (`ToSpotNoLine`) takes out the atom `m-move-line` refuses at its step 5, and
/// the checker names the step by this invariant.
#[test]
fn collateral_taken_out_past_the_line_is_named() {
    use ex_model::vector::Trouble;
    assert!(vector::write(&file("m-move-line"), Faults::NONE).is_ok());
    match vector::write(&file("m-move-line"), Faults::one(Fault::ToSpotNoLine)) {
        Err(Trouble::Invariant(5, t)) => assert!(
            t.starts_with("I17: ToSpot") && t.contains("left its sender weaker with no margin test passed after it: bob in market 1, token 1"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// Rule 15 and the interest of the action's own clock step (run 5; why the streams count a
/// repayment "weaker by the raw figures alone"; R1: THE READING, "never weaker than the
/// position as time left it at this action"). The state of `payback-not-under-break-even`
/// before carol's sale: bob is inside his line (nobody is covered) and owes `D` against `C`
/// base. An hour later he sends `payBack(30,000)`. The action's clock step charges the hour's
/// interest first: the shares he had are worth `Dp`. The sale then repays a little over 30,000
/// for some 300 base and a fee of 1: he owes `D'` against `C'`. The figures are `REPAID`.
/// THE RULE'S READING, the debt before at the share price after: `C' * Dp >= C * D'`: not
/// weaker, the sale was over his break-even.
/// THE RAW FIGURES, the debt before the action began: `C' * D < C * D'`: lower, by the hour's
/// interest alone (the sale gained less over his break-even than the hour charged); a `poke`
/// would have charged it too.
/// (Until 19 Dec 01:20 this was shown an hour after the vector's last step, where bob is
/// outside his line: the clock's K1 now covers him there, in his own action, before the sale.)
#[test]
fn a_repayment_is_not_weakened_by_its_own_sale_though_interest_is_charged() {
    use ex_model::stage2::Action2;
    /// (`D`, `C`, `Dp`, repaid, `D'`, `C'`).
    const REPAID: (u64, u64, u64, u64, u64, u64) = (
        501_086_550,
        5_369_071,
        501_089_412,
        30_037,
        501_059_374,
        5_368_770,
    );
    let time = 1006 + 3600;
    let m = {
        let mut m = at("payback-not-under-break-even", 7, Faults::NONE);
        m.at_block(time);
        m
    };
    let key = ("bob".to_string(), 1);
    let bob = |m: &Model| {
        let p = &m.s2.positions[&key];
        (m.debt(1, 1, p.ds[1]), p.held[0])
    };
    let act = Action::Two(Action2::PayBack {
        market: 1,
        amount: 30_000,
        worst_price: ANY_SELL,
    });
    let (next, out) = m.step(time, "bob", &act).unwrap();
    assert!(out.more.covers.is_empty(), "nobody is outside");
    let debt = &next.s2.markets[&1].debt[1];
    let after_clock = ex_model::debt::debt_of(m.s2.positions[&key].ds[1], debt.sd, debt.ds);
    let ((d, c), (d1, c1)) = (bob(&m), bob(&next));
    let repaid = out.more.take.expect("a repayment").repaid;
    assert_eq!((d, c, after_clock, repaid, d1, c1), REPAID);
    let (d, c, dp, d1, c1) = (
        d as u128,
        c as u128,
        after_clock as u128,
        d1 as u128,
        c1 as u128,
    );
    assert!(c1 * dp >= c * d1, "the rule's reading");
    assert!(c1 * d < c * d1, "the raw figures");
    ex_model::check2::never_weaker(&m, "bob", &act, &next, &out).unwrap();
    // PLANTED: with the pool's proceeds rounded up the typed figures no longer come out. (The
    // rule before sells the same here, the pool being over his break-even; the rule's reading
    // is seen red in `a_repayment_sells_nothing_under_break_even`.)
    let mut bent = m.clone();
    bent.faults = Faults::one(Fault::PoolSellRoundsUp);
    let (bent, _) = bent.step(time, "bob", &act).unwrap();
    assert_ne!(bob(&bent), (REPAID.4, REPAID.5));
}

/// Rule 4b under stage 2, THE RULE (run 5, R1; the coordinator's decision on the stale read,
/// shape (a)): `inProportion`'s answer is exact for an entry when the same transaction poked
/// the market first. The vector `proportion-after-poke`: the read before the poke and the read
/// after it differ (the un-poked read is stale: the clock step's interest and cover are still
/// to come); the entry made with the second answer in the poke's block converts NOTHING: it
/// sends two transfers (her base, her quote) and no leg, and the shares are those of what she
/// brought.
/// PLANTED (ClockTwice): the entry's clock step made again after the poke charges interest a
/// second time: the entry is off the proportion and converts.
/// PLANTED (ClockNoCover): the poke leaves bob's cover unmade; the entry's own K1 makes it,
/// the rows move, and the entry converts.
#[test]
fn a_read_after_a_poke_is_exact_for_the_entry() {
    let name = "proportion-after-poke";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (stale, read, entry) = (n - 4, n - 2, n - 1);
    assert_eq!(v["steps"][stale]["action"], "inProportion");
    assert_eq!(v["steps"][read]["action"], "inProportion");
    assert_eq!(v["steps"][entry]["action"], "enterPool");
    let answer = |v: &serde_json::Value, step: usize| num(result(v, step));
    // TYPED: the read before the poke, the read after it.
    assert_eq!(
        (answer(&v, stale), answer(&v, read)),
        (99_130_599, 98_987_196)
    );
    // An entry of 1,000,000 base and `quote` in the poke's block, from the state the vector
    // reaches before its entry under `history`, sent under `faults`: (sold, bought, fee, paid
    // in base and quote, returned quote, cover steps).
    let time = v["steps"][entry]["time"].as_u64().unwrap() as u32;
    let enters = |history: Faults, faults: Faults, quote: u128| {
        let mut before = at(name, entry, history);
        before.faults = faults;
        let args = serde_json::json!({
            "market": 1, "base": "1000000", "quote": quote.to_string(), "atLeast": "0"
        });
        let action = vector::action("enterPool", &args).unwrap();
        let (_, out) = before.step(time, "alice", &action).expect("the entry");
        let ex_model::model::Answer::Enter(r) = &out.result else {
            panic!("an entry's answer")
        };
        (
            r.sold.base + r.sold.quote,
            r.bought.base + r.bought.quote,
            r.fee,
            (r.paid_in.base, r.paid_in.quote),
            r.returned.quote,
            out.more.covers.len(),
        )
    };
    // THE RULE: nothing sold, nothing bought, no fee, no cover; what she brought goes in, less
    // the 155 quote that do not make a whole share.
    assert_eq!(
        enters(Faults::NONE, Faults::NONE, 98_987_196),
        (0, 0, 0, (1_000_000, 98_987_041), 155, 0)
    );
    assert_eq!(num(&result(&v, entry)["sold"]["quote"]), 0);
    // PLANTED (ClockTwice): the interest is charged again, bob is outside again, covered
    // again, and the entry converts.
    let twice = enters(Faults::NONE, Faults::one(Fault::ClockTwice), 98_987_196);
    assert!(twice.0 > 0 && twice.5 == 1, "{twice:?}");
    // PLANTED (ClockNoCover) from the vector's start: the poke leaves the cover unmade, the
    // read after it answers another figure, and an entry made with that answer converts: its
    // own K1 makes the cover and the rows move under it.
    let no_cover = Faults::one(Fault::ClockNoCover);
    let unmade = vector::write(&file(name), no_cover).unwrap();
    assert!(transfers(&unmade, entry - 2).is_empty(), "the poke");
    let unmade_read = num(result(&unmade, read));
    assert_ne!(unmade_read, 98_987_196);
    let left = enters(no_cover, no_cover, unmade_read);
    assert!(left.0 > 0 && left.5 == 1, "{left:?}");
}

/// A FINDING beside it (R1): `proportion-after-poke-crowd`. Three positions are outside and one
/// action covers two: the poke covers two, the read is answered, and the entry in the same
/// block covers the third with its own K1, so it converts the difference; a third read and a
/// second entry in the block convert nothing.
#[test]
fn a_read_after_a_poke_is_not_exact_past_the_cover_bound() {
    let name = "proportion-after-poke-crowd";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (poke, first, second) = (n - 5, n - 3, n - 1);
    assert_eq!(v["steps"][poke]["action"], "poke");
    let sends = |step: usize| transfers(&v, step).len();
    println!(
        "proportion-after-poke-crowd: the reads {} (before the poke), {} (after it), {} (after the first entry); the poke's transfers {:?}; the first entry's {:?}; the second's {:?}",
        num(result(&v, n - 6)), num(result(&v, n - 4)), num(result(&v, n - 2)),
        transfers(&v, poke), transfers(&v, first), transfers(&v, second)
    );
    // TYPED. The reads: before the poke, after it, after the first entry.
    assert_eq!(
        [n - 6, n - 4, n - 2].map(|i| num(result(&v, i))),
        [99_131_596, 98_909_115, 98_795_858]
    );
    // The poke's clock step covered two (two transfers a step): carol and dave.
    assert_eq!(sends(poke), 4);
    // The first entry's own K1 covered bob (the third), and the entry CONVERTED: it sold
    // 56,511 quote for 572 base, fee 57.
    let converted = |step: usize| {
        let r = result(&v, step);
        (
            num(&r["sold"]["quote"]),
            num(&r["bought"]["base"]),
            num(&r["fee"]),
            sends(step),
        )
    };
    assert_eq!(converted(first), (56_511, 572, 57, 5));
    assert_eq!(transfers(&v, first)[0].0, "ex.bob.17.1");
    // The second entry, with the third read: nothing.
    assert_eq!(converted(second), (0, 0, 0, 3));
}

/// Rule 15, the coordinator's readings at rule 15, 19 Dec, (2): NOTHING SOLD IS ACCEPTED, and
/// the covers of the action's own clock step stand. The vector `payback-nothing-sold`: bob is
/// outside his line when dave sends `payBack` at a worst price over the market's. THE RULE:
/// accepted with nothing traded and nothing repaid, `stopped` 0; its clock step's K1 covered
/// bob: 197,893 base leave his margin row for the pool (197,596 sold, the fee 198, the pot's
/// 99 of the penalty) and the reward, 98, goes to dave's spot row; bob holds 5,206,641. The
/// same `payBack` again in that block: accepted, nothing sent.
/// PLANTED (NothingSoldRefused, the rule before): `nothing done`, and bob's cover is undone
/// with it: he still holds 5,404,632 and is outside his line.
#[test]
fn a_repayment_that_sells_nothing_keeps_its_clock_steps_cover() {
    let name = "payback-nothing-sold";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (first, again) = (n - 2, n - 1);
    let bob = |faults: Faults| at(name, n, faults).s2.positions[&("bob".to_string(), 1)].held[0];
    let r = result(&v, first);
    assert_eq!(
        [&r["base"], &r["quote"], &r["repaid"], &r["stopped"]].map(num),
        [0, 0, 0, 0]
    );
    let sent = transfers(&v, first);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        (sent[0].0.as_str(), sent[0].1.as_str(), sent[0].3.as_str()),
        ("ex.bob.17.1", "ex.ex.18.1", "197893")
    );
    assert_eq!(
        (sent[1].0.as_str(), sent[1].1.as_str(), sent[1].3.as_str()),
        ("ex.bob.17.1", "ex.dave.16.0", "98")
    );
    assert!(expect(&v, again)["refused"].is_null());
    assert!(transfers(&v, again).is_empty());
    assert_eq!(bob(Faults::NONE), 5_206_641);
    // PLANTED: the rule before refuses, and the cover its clock step made is undone.
    let planted = Faults::one(Fault::NothingSoldRefused);
    let old = vector::write(&file(name), planted).unwrap();
    assert_eq!(expect(&old, first)["refused"], "nothing done");
    assert_eq!(expect(&old, again)["refused"], "nothing done");
    assert_eq!(bob(planted), 5_404_632);
}

/// C4b's EXACT MARGIN (R1, the derived form), the vector `interest-bound-penalty` by typed
/// figures: `interest-bound`'s script on a market whose penalty is 10% (`penaltyPpm` 100,000),
/// so `FF0` = 1,000,000 + 1,000 + 100,000 = 1,101,000. THE DERIVATION: (1) a position beside
/// the weakest owes `ceil(e)`, `e = ds * SD / DS` exact, so under `e + 1`, and `e` is over
/// `min_position - 1`; (2) so it owes under `e * (1 + 1 / (min_position - 1))`, and I16 asks
/// `FF0` ppm of what it owes: the rounding costs under `FF0 / (min_position - 1)` ppm; (3) the
/// weakest is the weakest by the exact figures, so when it passes at `FF0 + ceil(FF0 /
/// (min_position - 1))` every position passes I16's own test at `FF0`. Here ceil(1,101,000 /
/// 9,999) = 111; the form before the derivation took it of 1,000,000: 101.
/// The starved position is bob's SHORT, the last of five (see `interest_stops_at_what_the_weakest_can_pay`).
/// Before the eighth poke (step 43): `SD` 13,579,033 base, bob's shares 8,598,524,526,592,000 of
/// 33,546,650,131,186,155 with 390,422,903 quote; the reference reserves 1,005,048,222 and
/// 99,497,713,351; C4 in full 1,116,085. The most that can be charged: by I16's own test
/// (1,101,000) 20,182; with 101 more 18,969; with 111 more, THE RULE, 18,848.
#[test]
fn the_interest_bound_takes_its_margin_of_the_whole_factor() {
    let name = "interest-bound-penalty";
    let (rr0, rr1) = (1_005_048_222u128, 99_497_713_351u128);
    let (sd, total, ds, c) = (
        13_579_033u128,
        33_546_650_131_186_155u128,
        8_598_524_526_592_000u128,
        390_422_903u128,
    );
    let before = at(name, 43, Faults::NONE);
    let (mk, m2) = (&before.markets[&1], &before.s2.markets[&1]);
    let bob = &before.s2.positions[&("bob".to_string(), 1)];
    assert_eq!(
        before.s2.reference_reserves(1, mk.x, mk.y),
        [rr0 as u64, rr1 as u64]
    );
    assert_eq!((m2.debt[0].sd as u128, m2.debt[0].ds), (sd, total));
    assert_eq!((bob.ds[0], bob.held[1] as u128), (ds, c));
    assert_eq!(m2.params.penalty_ppm, 100_000);
    assert_eq!(
        (1_101_000u64.div_ceil(9_999), 1_000_000u64.div_ceil(9_999)),
        (111, 101)
    );
    let can = |j: u128, ff0: u128| {
        let s = sd + j;
        let d = (ds * s).div_ceil(total);
        let z = rr0 - s;
        c * z * z * 1_000_000 >= d * (rr0 * rr1) * ff0
    };
    assert!(!can(1_116_085, 1_101_000));
    assert!(can(20_182, 1_101_000) && !can(20_183, 1_101_000));
    assert!(can(18_969, 1_101_101) && !can(18_970, 1_101_101));
    assert!(can(18_848, 1_101_111) && !can(18_849, 1_101_111));
    let debt = |step: usize, faults: Faults| at(name, step, faults).s2.markets[&1].debt[0].sd;
    assert_eq!(debt(44, Faults::NONE), 13_579_033 + 18_848);
    // PLANTED (InterestBoundOfOne): the margin taken of 1,000,000: 121 more is charged, and
    // the checker, which has its own copy of the bound, names the step (I7).
    let planted = Faults::one(Fault::InterestBoundOfOne);
    assert_eq!(debt(44, planted), 13_579_033 + 18_969);
    match vector::write(&file(name), planted) {
        Err(vector::Trouble::Invariant(43, t)) => assert_eq!(
            t,
            "I7: market 1 token 0: SD went from 13579033 to 13598002; interest 18848, borrowed 0, repaid at most 0"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// F of the coordinator's 22:30 decisions, A FINDING: K2a is not unreachable. `payBack`'s sale
/// is the one taking leg K1a never stops, and there K2a alone can end a leg: the vector
/// `payback-lend-level-held`, step 44. The crowd of `interest-bound` on a build with LEND, one
/// cover step an action: the clock step of dave's `payBack` is the market's eighth thirty-day
/// step, K1's turn is quote's and its one cover is carol's long; bob's short, the last of the
/// five, has had no step and is still outside, and alice's lend order (2,000,000 base at
/// 98.75) is beyond what bob's line reaches, so K2's first sentence does not count it. Dave's
/// sale buys 904,999 base from the pool up to that price and ends: `stopped` 2.
#[test]
fn k2a_alone_ends_a_paybacks_sale() {
    let name = "payback-lend-level-held";
    let v = file(name);
    let step = &v["steps"][44];
    assert_eq!(
        (step["sender"].as_str(), step["action"].as_str()),
        (Some("dave"), Some("payBack"))
    );
    assert_eq!(
        [
            num(&result(&v, 44)["base"]),
            num(&result(&v, 44)["levels"]),
            num(&result(&v, 44)["stopped"])
        ],
        [904_999, 0, 2]
    );
    // Pressed again in the block: the action's one cover step is bob's (the turn is
    // base's), nobody is outside, and the sale goes on to the end of his debt.
    assert_eq!(
        [
            num(&result(&v, 45)["base"]),
            num(&result(&v, 45)["covers"]),
            num(&result(&v, 45)["stopped"])
        ],
        [3_647_642, 1, 0]
    );
    let play = |faults: Faults| {
        let mut m = at(name, 44, Faults::NONE);
        m.faults = faults;
        let act = vector::action("payBack", &step["args"]).unwrap();
        m.step(step["time"].as_u64().unwrap() as u32, "dave", &act)
            .expect("dave's payBack")
            .0
    };
    let of = |m: &Model, who: &str| m.s2.positions[&(who.to_string(), 1)].clone();
    let owes = |m: &Model| m.debt(1, 0, of(m, "dave").ds[0]);
    let lent = |m: &Model| m.s2.lend.values().map(|l| l.sl).sum::<u128>();
    let before = at(name, 44, Faults::NONE);
    assert_eq!(before.s2.lend.len(), 1);
    let m = play(Faults::NONE);
    // Bob is outside when the sale begins and after it; the level is whole.
    assert!(!m.inside_position(1, &of(&m, "bob")));
    assert!(m.inside_position(1, &of(&m, "carol")));
    assert_eq!(lent(&m), lent(&before));
    assert!(owes(&m) > 0);
    // PLANTED (K2Off): K2's first sentence off changes nothing: bob does not count the level.
    let first_off = play(Faults::one(Fault::K2Off));
    assert_eq!(owes(&first_off), owes(&m));
    assert_eq!(lent(&first_off), lent(&before));
    // PLANTED (K2aOff): the sale goes on into the lend level while bob is outside.
    let off = play(Faults::one(Fault::K2aOff));
    assert!(owes(&off) < owes(&m));
    assert!(lent(&off) < lent(&before));
    assert!(!off.inside_position(1, &of(&off, "bob")));
}

/// THE CHECK beside it (the coordinator's answer 3): a TRADE's legs are ended before their
/// first by K1a (and by K1b's last resort) whenever somebody is outside, so K2a's condition
/// can never be the one that ends a trade's leg; the model panics if it is. Under the
/// rules: carol's buy of 20,000,000 base at the state before step 44 is accepted and its
/// legs end before their first (`stopped` 2).
#[test]
fn a_trades_legs_end_before_k2a_is_asked() {
    let (m, time, buy) = a_buy_into_the_lend_level();
    let (after, out) = m.step(time, "carol", &buy).expect("carol's take");
    let take = out.more.take.expect("a take");
    assert_eq!((take.stopped, out.more.covers.len()), (2, 1));
    let bob = &after.s2.positions[&("bob".to_string(), 1)];
    assert!(!after.inside_position(1, bob));
}

/// PLANTED (HoldSkipped): K1a and K1b's last resort are skipped; carol's legs begin while
/// bob is outside, reach alice's lend level, and the check trips.
#[test]
#[should_panic(expected = "K2a's condition would end a trade's leg")]
fn the_check_at_k2a_trips_when_the_hold_is_skipped() {
    let (mut m, time, buy) = a_buy_into_the_lend_level();
    m.faults = Faults::one(Fault::HoldSkipped);
    let _ = m.step(time, "carol", &buy);
}

fn a_buy_into_the_lend_level() -> (Model, u32, Action) {
    let name = "payback-lend-level-held";
    let v = file(name);
    let time = v["steps"][44]["time"].as_u64().unwrap() as u32;
    let mut args = file("hold-take-out")["steps"][22]["args"].clone();
    args["side"] = serde_json::json!(0);
    args["amount"] = serde_json::json!("20000000");
    args["worstPrice"] = serde_json::json!({ "quote": "18446744073709551615", "base": "1" });
    let buy = vector::action("take", &args).unwrap();
    (at(name, 44, Faults::NONE), time, buy)
}

/// E of the coordinator's 22:30 decisions, the vector `hold-take-out` by typed figures: K1a
/// for what is taken out of a margin row or a lend order. One cover step an action; bob,
/// carol and dave are outside. Step 23, alice's `toSpot` of 1,000,000 base: the clock step
/// covers bob (586,400 base sold for 58,096,260 quote, reward 293 to her); two are still
/// outside: ACCEPTED, nothing moved, event 18. (Run 5, C of 21:50: the noticed order counts
/// whole at its end, so the covers are smaller than under the thinning, 798,867 then.)
/// Step 24, her `endNotice`, a leaving now: carol is covered (592,084 for 58,616,882); dave
/// is outside: the order stays, event 18 (action 5). Step 25, her `cancel`: dave is covered
/// (592,158 for 58,623,642); nobody is outside, and the covers the leaving causes have no
/// step left: the order stays, event 18. Step 26, `toSpot` again: 1,000,000 move. Steps
/// 27, 28, 29, `cancel`: one cover the leaving causes at each press (carol, dave, bob:
/// 100,504 for 9,949,896 each); at the third the order leaves.
#[test]
fn what_is_taken_out_waits_for_the_covers_and_each_press_moves_on() {
    use ex_model::stage2::Event2;
    let name = "hold-take-out";
    let v = file(name);
    let play = |n: usize, faults: Faults| {
        let step = &v["steps"][n];
        let mut m = at(name, n, Faults::NONE);
        m.faults = faults;
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        m.step(step["time"].as_u64().unwrap() as u32, "alice", &act)
    };
    let row = |m: &Model| m.ledger.balance(&ex_model::Address::margin("alice", 1), 1);
    let outside = |m: &Model| {
        ["bob", "carol", "dave"]
            .iter()
            .filter(|who| !m.inside_position(1, &m.s2.positions[&(who.to_string(), 1)]))
            .count()
    };
    let waits = |o: &ex_model::Outcome| {
        o.more
            .events
            .iter()
            .filter_map(|e| match e {
                Event2::CoversFirst {
                    account,
                    market,
                    action,
                    token,
                    amount,
                    order,
                } => Some((account.clone(), *market, *action, *token, *amount, *order)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let before = at(name, 23, Faults::NONE);
    assert_eq!(
        (row(&before), before.s2.markets[&1].params.covers_per_action),
        (3_000_000, 1)
    );
    // Step 23: one cover, two still outside, nothing moved, the event.
    let (m, o) = play(23, Faults::NONE).expect("accepted");
    let c = &o.more.covers[0];
    assert_eq!(
        (
            o.more.covers.len(),
            c.account.as_str(),
            c.sold,
            c.raised,
            c.reward
        ),
        (1, "bob", 586_400, 58_096_260, 293)
    );
    assert_eq!((outside(&m), row(&m)), (2, 3_000_000));
    assert_eq!(waits(&o), [("alice".to_string(), 1, 1, 1, 1_000_000, 0)]);
    // PLANTED (TakeOutRefused), the rule before E: refused, and the refusal undoes the cover.
    assert_eq!(
        play(23, Faults::one(Fault::TakeOutRefused)).unwrap_err(),
        "covers come first"
    );
    // PLANTED (TakeOutPastBacklog): it moves although two are outside.
    let (past, o) = play(23, Faults::one(Fault::TakeOutPastBacklog)).expect("accepted");
    assert_eq!((outside(&past), row(&past)), (2, 2_000_000));
    assert!(waits(&o).is_empty());
    // Step 24 (C of 21:50): `endNotice` is a leaving. Carol is covered, dave is outside: the
    // order stays lendable, event 18 with action 5.
    let (m, o) = play(24, Faults::NONE).expect("accepted");
    let c = &o.more.covers[0];
    assert_eq!(
        (o.more.covers.len(), c.account.as_str(), c.sold, c.raised),
        (1, "carol", 592_084, 58_616_882)
    );
    assert_eq!(outside(&m), 1);
    assert_eq!(m.s2.lend_orders[&2].sl, 198_000_000);
    assert_eq!(waits(&o), [("alice".to_string(), 1, 5, 0, 0, 2)]);
    // Step 25: the lend order's `cancel`: dave covered, nobody outside; the covers its
    // leaving causes have no step left in this action: the order stays.
    let (m, o) = play(25, Faults::NONE).expect("accepted");
    let c = &o.more.covers[0];
    assert_eq!(
        (o.more.covers.len(), c.account.as_str(), c.sold, c.raised),
        (1, "dave", 592_158, 58_623_642)
    );
    assert_eq!(outside(&m), 0);
    assert!(m.orders.contains_key(&2) && m.s2.lend_orders[&2].sl == 198_000_000);
    assert_eq!(waits(&o), [("alice".to_string(), 1, 3, 0, 0, 2)]);
    assert_eq!(
        play(25, Faults::one(Fault::TakeOutRefused)).unwrap_err(),
        "covers come first"
    );
    // PLANTED (LeavePastBound): it leaves with its covers not made: all three are outside.
    let (past, o) = play(25, Faults::one(Fault::LeavePastBound)).expect("accepted");
    assert!(!past.orders.contains_key(&2) && waits(&o).is_empty());
    assert_eq!(outside(&past), 3);
    // `cancelAll` in its place: her ordinary order leaves, the lend order stays, event 18.
    let all = vector::action("cancelAll", &serde_json::json!({ "market": 1 })).unwrap();
    let time = v["steps"][25]["time"].as_u64().unwrap() as u32;
    let (m, o) = at(name, 25, Faults::NONE)
        .step(time, "alice", &all)
        .expect("accepted");
    assert!(!m.orders.contains_key(&1) && m.orders.contains_key(&2));
    assert_eq!(waits(&o), [("alice".to_string(), 1, 4, 0, 0, 2)]);
    // Step 26: `toSpot` again: nobody is outside (a position that needs the order is inside
    // while the order counts), and the 1,000,000 move with no cover.
    let (m, o) = play(26, Faults::NONE).expect("accepted");
    assert!(o.more.covers.is_empty() && waits(&o).is_empty());
    assert_eq!((outside(&m), row(&m)), (0, 2_000_000));
    // Steps 27, 28, 29: each press makes the one cover the leaving causes that an action
    // carries; the third takes the order.
    for (n, who, leaves) in [(27, "carol", false), (28, "dave", false), (29, "bob", true)] {
        let (m, o) = play(n, Faults::NONE).expect("accepted");
        let c = &o.more.covers[0];
        assert_eq!(
            (
                o.more.covers.len(),
                c.account.as_str(),
                c.sold,
                c.raised,
                c.penalty,
                c.reward
            ),
            (1, who, 100_504, 9_949_896, 100, 0),
            "step {n}"
        );
        assert_eq!(outside(&m), 0, "step {n}");
        assert_eq!(m.orders.contains_key(&2), !leaves, "step {n}");
        assert_eq!(waits(&o).len(), !leaves as usize, "step {n}");
    }
}

/// K1 TAKES TURNS (run 5, the coordinator's decision on K1's order, 19 Dec), the vector
/// `turn-long-short` by typed figures. One cover step an action, the rate 100% a year, a
/// thirty-day clock step. Bob is short 5,000,000 base (he owes 5,005,000 with 926,102,058
/// quote, at his line); carol is long (she owes 498,009,966 quote with 9,215,712 base, at
/// hers). Four pokes thirty days apart (steps 11 to 14): each one's interest puts BOTH
/// outside, and the clock's K1 has one step. WITH TURNS: carol, bob, carol, bob. Bob is
/// covered at the SECOND step (he owes 5,861,551: 186,828,800 quote sold for 1,868,166
/// base, penalty 186,828) and at the fourth (4,676,811: 147,737,811 for 1,477,231, penalty
/// 147,737): 334,566,611 quote sold and 334,565 of penalty in all. UNDER THE FIXED ORDER
/// (planted `CoverFixedOrder`: quote first, always) every one of the four steps is carol's
/// and BOB WAITS: 120 days outside his line with no step, his debt 5,005,000 -> 6,864,693.
/// Only the `cover` of step 15 (two steps asked; the clock's one is carol's again) reaches
/// him: ONE step sells 401,871,108 quote for 4,028,366 base, penalty 401,871: 67,306 more
/// penalty (20%) and 67,304,497 more of his collateral sold than with turns.
#[test]
fn k1_takes_turns() {
    let name = "turn-long-short";
    let v = file(name);
    let play = |faults: Faults| {
        let mut m = at(name, 11, Faults::NONE);
        m.faults = faults;
        let mut seen = vec![];
        for (i, step) in v["steps"].as_array().unwrap().iter().enumerate().skip(11) {
            let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
            let (next, out) = m
                .step(
                    step["time"].as_u64().unwrap() as u32,
                    step["sender"].as_str().unwrap(),
                    &act,
                )
                .expect("accepted");
            for c in &out.more.covers {
                seen.push((i, c.account.clone(), c.debt, c.sold, c.raised, c.penalty));
            }
            m = next;
        }
        (seen, m)
    };
    let step = |i: usize, who: &str, debt: u64, sold: u64, raised: u64, penalty: u64| {
        (i, who.to_string(), debt, sold, raised, penalty)
    };
    let start = at(name, 11, Faults::NONE);
    let of = |m: &Model, who: &str| m.s2.positions[&(who.to_string(), 1)].clone();
    assert_eq!(
        (
            of(&start, "bob").held[1],
            start.debt(1, 0, of(&start, "bob").ds[0])
        ),
        (926_102_058, 5_005_000)
    );
    assert_eq!(
        (
            of(&start, "carol").held[0],
            start.debt(1, 1, of(&start, "carol").ds[1])
        ),
        (9_215_712, 498_009_966)
    );
    assert_eq!(
        (
            start.s2.markets[&1].params.covers_per_action,
            start.s2.markets[&1].cover_turn
        ),
        (1, 1)
    );
    let (turns, m) = play(Faults::NONE);
    assert_eq!(
        turns,
        [
            step(11, "carol", 538_942_292, 901_870, 90_105_736, 901),
            step(12, "bob", 5_861_551, 186_828_800, 1_868_166, 186_828),
            step(13, "carol", 525_650_019, 1_655_398, 165_585_809, 1_655),
            step(14, "bob", 4_676_811, 147_737_811, 1_477_231, 147_737),
            step(15, "carol", 389_658_604, 628_323, 62_891_909, 628),
        ]
    );
    assert_eq!(186_828_800 + 147_737_811, 334_566_611);
    assert_eq!(186_828 + 147_737, 334_565);
    assert_eq!(
        (of(&m, "bob").held[1], m.debt(1, 0, of(&m, "bob").ds[0])),
        (590_866_315, 3_199_581)
    );
    // PLANTED (CoverFixedOrder): quote first, always. Bob has no step in four pokes.
    let (fixed, f) = play(Faults::one(Fault::CoverFixedOrder));
    assert_eq!(
        fixed,
        [
            step(11, "carol", 538_942_292, 901_870, 90_105_736, 901),
            step(12, "carol", 485_727_233, 815_013, 81_288_300, 815),
            step(13, "carol", 437_680_490, 735_649, 73_259_143, 735),
            step(14, "carol", 394_373_788, 663_881, 66_019_934, 663),
            step(15, "carol", 328_353_917, 100_322, 9_968_965, 100),
            step(15, "bob", 6_864_693, 401_871_108, 4_028_366, 401_871),
        ]
    );
    assert_eq!(401_871 - 334_565, 67_306);
    assert_eq!(401_871_108 - 334_566_611, 67_304_497);
    assert_eq!(
        (of(&f, "bob").held[1], f.debt(1, 0, of(&f, "bob").ds[0])),
        (523_427_207, 2_836_328)
    );
    // The checker holds the turn apart from the engine: under the fixed order it names the
    // second poke, where the turn was base's, the step covered quote and bob is outside.
    match vector::write(&v, Faults::one(Fault::CoverFixedOrder)) {
        Err(vector::Trouble::Invariant(12, t)) => assert_eq!(
            t,
            "K1's turn: market 1: it was token 0's turn, a step covered the other token ([1]), and bob, owing token 0, is outside its line"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // PLANTED (TurnNotKept): the stored figure is not moved by a cover step: the first poke.
    match vector::write(&v, Faults::one(Fault::TurnNotKept)) {
        Err(vector::Trouble::Invariant(11, t)) => assert_eq!(
            t,
            "K1's turn: market 1: the turn was 1 and the action's cover steps covered [1]; it is 1 and should be 0"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// What the step check says of a vector's step `n` when it is played with `faults` planted
/// on the state the plain rules leave before it (`Err`: the step was refused, its text).
fn checked(name: &str, n: usize, faults: Faults) -> Result<Result<(), String>, String> {
    let v = file(name);
    let step = &v["steps"][n];
    let mut before = at(name, n, Faults::NONE);
    before.faults = faults;
    let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
    let (after, out) = played(name, n, faults)?;
    Ok(ex_model::check::check_step(
        &before,
        step["sender"].as_str().unwrap(),
        &act,
        &after,
        &out,
    ))
}

/// An entry in proportion made on a state: what it answers, or its refusal.
fn enter_in(
    m: &Model,
    time: u32,
    (token, amount, at_most): (u32, u64, u64),
) -> Result<ex_model::model::EnterResult, String> {
    let action = Action::EnterInProportion {
        market: 1,
        token,
        amount,
        at_most,
    };
    m.step(time, "alice", &action).map(|(_, o)| match o.result {
        Answer::Enter(r) => r,
        other => panic!("{other:?}"),
    })
}

/// Rule 4c under stage 2 (run 5, the coordinator's points 1 to 3), AT THE CROWD STATE: the
/// entry makes the action's clock step and K1 FIRST and reads its figure from the rows they
/// leave. Vector `proportion-enter-crowd`: three longs outside; alice's `poke` covers two
/// (carol, dave); bob is still outside. Erin reads 98,909,115 quote for 1,000,000 base and
/// 1,011,030 base for 100,000,000 quote.
/// FROM QUOTE with `atMost` 1,011,030: the entry's own cover of bob sells his base into the
/// pool, the figure of base is 1,012,190: `too much`, and bob's cover does not stand.
/// FROM BASE with `atMost` 98,909,115: the same cover is made by the entry (576,321 base sold
/// for 56,970,260 quote; 577,186 leave bob's margin row for the pool with the fee 577 and the
/// pot's 288 of the penalty 576; the reward 288 to alice), the figure of quote fell, and the
/// entry itself sells and buys nothing: 993,948 shares for (1,000,000, 98,795,627), every
/// trade field 0, `returned` 0, five transfers: the cover's two, then the entry's three.
/// Then a read of 1,012,190 and the entry from quote with it: exact, three transfers.
#[test]
fn an_entry_in_proportion_makes_its_clock_step_and_covers_first() {
    let name = "proportion-enter-crowd";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (refused_one, made, last) = (n - 4, n - 3, n - 1);
    assert_eq!(v["steps"][n - 7]["action"], "poke");
    assert_eq!(
        [n - 6, n - 5, n - 2].map(|i| num(result(&v, i))),
        [98_909_115, 1_011_030, 1_012_190]
    );
    // The third is outside when the entries come; the refused entry's cover does not stand.
    assert_eq!(outside_of(&at(name, refused_one, Faults::NONE)), ["bob"]);
    assert_eq!(refused(&v, refused_one), "too much");
    assert_eq!(outside_of(&at(name, made, Faults::NONE)), ["bob"]);
    // The entry that is made covers him first.
    let (after, out) = played(name, made, Faults::NONE).unwrap();
    assert!(outside_of(&after).is_empty());
    assert_eq!(
        steps_of(&out),
        [("bob".to_string(), 576_321, 56_970_260, 576, 288)]
    );
    assert_eq!(
        transfers(&v, made),
        [
            t("ex.bob.17.1", "ex.ex.18.1", 1, "577186"),
            t("ex.bob.17.1", "ex.alice.16.0", 1, "288"),
            t("ex.alice.16.0", "ex.ex.18.1", 1, "1000000"),
            t("ex.alice.16.0", "ex.ex.18.1", 2, "98795627"),
            t("ex.ex.0.0", "ex.alice.16.0", 3, "993948"),
        ]
    );
    let said = |step: usize| {
        let r = result(&v, step);
        (
            [&r["shares"], &r["paidIn"]["base"], &r["paidIn"]["quote"]].map(num),
            [
                &r["sold"]["base"],
                &r["sold"]["quote"],
                &r["bought"]["base"],
                &r["bought"]["quote"],
                &r["fee"],
                &r["levels"],
                &r["returned"]["base"],
                &r["returned"]["quote"],
            ]
            .map(num),
        )
    };
    assert_eq!(said(made), ([993_948, 1_000_000, 98_795_627], [0; 8]));
    assert_eq!(said(last), ([1_006_064, 1_012_189, 99_999_923], [0; 8]));
    assert_eq!(transfers(&v, last).len(), 3);
    let one = Faults::one;
    // PLANTED (EnterFigureStale): the figure read before the covers is not the proportion of
    // the rows they leave: rule 4 would convert the difference, a leg, which the entry
    // refuses: `fault: leg` where the rule says `too much` and where it accepts.
    for step in [refused_one, made] {
        assert_eq!(
            played(name, step, one(Fault::EnterFigureStale)).map(|_| ()),
            Err("fault: leg".to_string())
        );
    }
    match vector::check(&file(name), one(Fault::EnterFigureStale)) {
        Err(vector::Trouble::Differs(text)) => assert_eq!(
            text,
            ".steps[22].expect.refused: expected \"too much\", the model has \"fault: leg\""
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // PLANTED (EnterNoCovers): no K1 of the entry's own. From quote it is accepted at the
    // read's figure with bob still outside, and the check names the figure of the rows its
    // covers leave; from base it is accepted with three transfers, and the check misses the
    // cover's.
    let (after, out) = played(name, refused_one, one(Fault::EnterNoCovers)).unwrap();
    assert_eq!(
        (outside_of(&after), out.transfers.len()),
        (vec!["bob".to_string()], 3)
    );
    assert_eq!(
        checked(name, refused_one, one(Fault::EnterNoCovers)),
        Ok(Err(
            "4c: accepted with 1012190 of the other token, over atMost 1011030".to_string()
        ))
    );
    assert_eq!(
        checked(name, made, one(Fault::EnterNoCovers)),
        Ok(Err(
            "4c: the action's transfers do not begin with those of its clock step and covers"
                .to_string()
        ))
    );
    // PLANTED (EnterGuardWholeAction): the leg guard reads the whole action, and the cover's
    // trade trips it.
    assert_eq!(
        played(name, made, one(Fault::EnterGuardWholeAction)).map(|_| ()),
        Err("fault: leg".to_string())
    );
    assert_eq!(
        played(name, refused_one, one(Fault::EnterGuardWholeAction)).map(|_| ()),
        Err("too much".to_string())
    );
    // PLANTED (EnterResultWithCovers): the cover's trade said in the entry's result.
    assert_eq!(
        checked(name, made, one(Fault::EnterResultWithCovers)),
        Ok(Err(
            "4c: a trade: sold Pair { base: 576321, quote: 0 }, bought Pair { base: 0, quote: 56970260 }, fee 577, levels 0"
                .to_string()
        ))
    );
    // PLANTED IN THE CHECK (CheckEnterFromBefore): compared with the figure of the rows as
    // the action found them, the entry the rules make is not rule 4's of the two amounts.
    assert_eq!(
        checked(name, made, one(Fault::CheckEnterFromBefore)),
        Ok(Err(
            "4c: the state is not the one enterPool(1000000, 98909115) leaves".to_string()
        ))
    );
    assert_eq!(checked(name, made, Faults::NONE), Ok(Ok(())));
}

/// Rule 4c under stage 2 (run 5, the coordinator's point 5): THE CLOCK STEP MOVES THE
/// PROPORTION BETWEEN A READ AND THE ENTRY, from both tokens. `atMost` = the read's answer is
/// refused when the figure rose and accepted when it fell.
/// `proportion-enter-clock-long`: bob owes 503,015,076 quote at 50,000 ppm a year; the pool
/// holds 995,000,000 base and 100,502,512,563 quote with 502,513 in the quote pot. The read:
/// ceil(1,000,000,000 * 100,503,015,076 / 995,000,000) = 101,008,055,353. An hour's interest,
/// 503,015,076 * 50,000 * 3,600 / (31,536,000 * 1,000,000) = 2,871, goes to the quote pot:
/// ceil(1,000,000,000 * 100,503,017,947 / 995,000,000) = 101,008,058,239.
/// `proportion-enter-clock-short`: carol owes 3,003,000 base; 1,003,000,000 base with 3,000 in
/// the base pot, 99,700,897,309 quote. The read: ceil(100,000,000,000 * 1,003,003,000 /
/// 99,700,897,309) = 1,006,012,009. An hour's interest, 17, goes to the base pot:
/// ceil(100,000,000,000 * 1,003,003,017 / 99,700,897,309) = 1,006,012,027.
#[test]
fn the_clock_step_moves_the_proportion_between_a_read_and_the_entry() {
    // (name; the token whose entry is refused, its amount, the read, the figure an hour on;
    // the other token's read; what the accepted entry says: shares, base, quote)
    for (name, up, down, said) in [
        (
            "proportion-enter-clock-long",
            (1, 1_000_000_000, 101_008_055_353u64, 101_008_058_239u64),
            990_020_050u64,
            [994_994_996, 990_020_022, 99_999_999_941],
        ),
        (
            "proportion-enter-clock-short",
            (2, 100_000_000_000, 1_006_012_009, 1_006_012_027),
            99_402_391_927,
            [997_005_974, 1_000_000_000, 99_402_390_231],
        ),
    ] {
        let v = run(name);
        let n = v["steps"].as_array().unwrap().len();
        let (rose, fell) = (n - 4, n - 3);
        let reads = [n - 6, n - 5].map(|i| num(result(&v, i)) as u64);
        let (read_up, read_down) = if up.0 == 1 {
            (reads[0], reads[1])
        } else {
            (reads[1], reads[0])
        };
        assert_eq!((read_up, read_down), (up.2, down), "{name}");
        // The figure rose: refused. It fell: accepted, no leg, at most (amount, figure).
        assert_eq!(refused(&v, rose), "too much", "{name}");
        let r = result(&v, fell);
        assert_eq!(
            [&r["shares"], &r["paidIn"]["base"], &r["paidIn"]["quote"]].map(num),
            said,
            "{name}"
        );
        assert_eq!(
            [&r["sold"]["base"], &r["sold"]["quote"], &r["fee"]].map(num),
            [0, 0, 0]
        );
        assert_eq!(transfers(&v, fell).len(), 3);
        // The figure of the entry, to the atom: one under it is `too much`, it is accepted.
        let m = at(name, rose, Faults::NONE);
        assert_eq!(
            enter_in(&m, 4604, (up.0, up.1, up.3 - 1)).map(|_| ()),
            Err("too much".to_string()),
            "{name}"
        );
        let r = enter_in(&m, 4604, (up.0, up.1, up.3)).unwrap();
        assert_eq!((r.sold, r.bought, r.fee), Default::default(), "{name}");
        // PLANTED (EnterFigureStale): the figure read before the clock step is accepted as
        // within `atMost` and is not the proportion of the rows the clock step leaves.
        assert_eq!(
            played(name, rose, Faults::one(Fault::EnterFigureStale)).map(|_| ()),
            Err("fault: leg".to_string()),
            "{name}"
        );
        assert!(matches!(
            vector::check(&file(name), Faults::one(Fault::EnterFigureStale)),
            Err(vector::Trouble::Differs(_))
        ));
        // PLANTED IN THE CHECK (CheckEnterFromBefore): the entry the rules make is refused
        // its pass.
        assert!(
            matches!(checked(name, fell, Faults::one(Fault::CheckEnterFromBefore)), Ok(Err(text)) if text.starts_with("4c: the state is not the one enterPool(")),
            "{name}"
        );
    }
}

/// Rule 4c under stage 2 and 4n: an entry in proportion nets against the exit queue first,
/// as `enterPool`. Vector `proportion-enter-netted`: alice waits with 50,000,000 shares of a
/// pool of 100,000,000 (100,000,000 base, 10,000,000,000 quote). Bob enters 1,000,000 base
/// in proportion: his result is what it is with nobody waiting (1,000,000 shares for
/// (1,000,000, 100,000,000)); 1,000,000 of the waiting shares are retired at once, so the
/// pool has the shares and reserves it had, 49,000,000 wait, and no `poolChanged` is sent.
/// Carol's entry from 6,000,000,000 quote is minted 60,000,000 and retires the other
/// 49,000,000: the pool ends at 111,000,000 shares.
#[test]
fn an_entry_in_proportion_nets_against_the_exit_queue() {
    let name = "proportion-enter-netted";
    let v = run(name);
    let said = |step: usize| {
        let r = result(&v, step);
        [&r["shares"], &r["paidIn"]["base"], &r["paidIn"]["quote"]].map(num)
    };
    assert_eq!(said(2), [1_000_000, 1_000_000, 100_000_000]);
    assert_eq!(said(3), [60_000_000, 60_000_000, 6_000_000_000]);
    let pool = |steps: usize, faults: Faults| {
        let m = at(name, steps, faults);
        let p = &m.markets[&1];
        (p.x, p.y, p.t)
    };
    assert_eq!(
        pool(3, Faults::NONE),
        (100_000_000, 10_000_000_000, 100_000_000)
    );
    assert_eq!(
        pool(4, Faults::NONE),
        (111_000_000, 11_100_000_000, 111_000_000)
    );
    let names = |step: usize| -> Vec<String> {
        expect(&v, step)["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(2), ["queueChanged"]);
    // PLANTED (EnterNotNetted): nothing is retired; the pool keeps his shares on top.
    let planted = Faults::one(Fault::EnterNotNetted);
    assert_eq!(pool(3, planted), (101_000_000, 10_100_000_000, 101_000_000));
    assert_eq!(
        checked(name, 2, planted),
        Ok(Err(
            "4c: the state is not the one enterPool(1000000, 100000000) leaves".to_string()
        ))
    );
    // PLANTED (QueueEventDifference): the state is the rule's and event 12 is not: what
    // stage 2 says of the action is compared too.
    assert_eq!(
        checked(name, 2, Faults::one(Fault::QueueEventDifference)),
        Ok(Err(
            "4c: what stage 2 says of the action (its covers, its events 7 and up) is not what its clock step, its covers and enterPool(1000000, 100000000) make".to_string()
        ))
    );
}

/// Rule 4c under stage 2 (run 5, the coordinator's point 6), AT THE BOUND OF THE BAND. Vector
/// `proportion-enter-band-edge`, one block, nobody owing: alice's sale leaves the pool at the
/// band's lower edge; the read says 97,498,774 quote for 1,000,000 base; bob's buy takes the
/// pool to the upper edge (he pays 2,500,195,225 quote, the fee 2,500,196 to the quote pot,
/// which then holds 101,244,783,818 with the reserve). The figure is then 102,501,210:
/// 97,498,774 * 1,025,000 / 975,000 = 102,498,711 by the band, and the fee's
/// 102,498,711 * 1,000 * 2,500,195,225 / (1,000,000 * 101,244,783,818) = 2,531 on top:
/// 102,501,242 to the band's own rounding. The bound stated to a caller, the band's ratio
/// and the whole fee: floor(97,498,774 * 1,025,000 * 1,001,000 / (975,000 * 1,000,000)) + 1
/// = 102,601,210.
#[test]
fn the_figure_rises_by_the_band_and_the_fee_in_a_block() {
    let name = "proportion-enter-band-edge";
    let v = run(name);
    assert_eq!(num(result(&v, 2)), 97_498_774);
    assert_eq!(num(&result(&v, 1)["stopped"]), 3);
    assert_eq!(
        [
            &result(&v, 4)["quote"],
            &result(&v, 4)["fee"],
            &result(&v, 4)["stopped"]
        ]
        .map(num),
        [2_500_195_225, 2_500_196, 3]
    );
    assert_eq!(refused(&v, 5), "too much");
    assert_eq!(v["steps"][6]["args"]["atMost"], "102601210");
    assert_eq!(num(&result(&v, 6)["paidIn"]["quote"]), 102_501_132);
    // The figure, to the atom, and under the band's ratio with the fee of what bob paid.
    let m = at(name, 5, Faults::NONE);
    assert_eq!(
        enter_in(&m, 1001, (1, 1_000_000, 102_501_209)).map(|_| ()),
        Err("too much".to_string())
    );
    assert!(enter_in(&m, 1001, (1, 1_000_000, 102_501_210)).is_ok());
    // PLANTED (BandTwice: the band at 5%): bob's buy ends further and the bound is not
    // kept: the entry with `atMost` at the bound is `too much`.
    let wide = at(name, 5, Faults::one(Fault::BandTwice));
    let mut plain = wide.clone();
    plain.faults = Faults::NONE;
    assert_eq!(
        enter_in(&plain, 1001, (1, 1_000_000, 102_601_210)).map(|_| ()),
        Err("too much".to_string())
    );
}

/// What an `enterPool` said: (shares, paidIn), then sold, bought, fee, levels, returned.
fn entered(o: &ex_model::Outcome) -> ([u64; 3], [u64; 8]) {
    let Answer::Enter(r) = &o.result else {
        panic!("{:?}", o.result)
    };
    (
        [r.shares, r.paid_in.base, r.paid_in.quote],
        [
            r.sold.base,
            r.sold.quote,
            r.bought.base,
            r.bought.quote,
            r.fee,
            r.levels as u64,
            r.returned.base,
            r.returned.quote,
        ],
    )
}

/// Whether a vector's `enterPool` step brings amounts EXACTLY in the proportion of the rows
/// the action finds (rule 4's own test).
fn exact_on_its_rows(name: &str, step: usize) -> bool {
    let v = file(name);
    let args = &v["steps"][step]["args"];
    let (rx, ry) = at(name, step, Faults::NONE).markets[&1].totals();
    num(&args["base"]) as u128 * ry == num(&args["quote"]) as u128 * rx
}

/// ONE RULE FOR BOTH ENTRIES (run 5, the coordinator's decision of 19 Dec): `enterPool` makes
/// its clock step and K1 FIRST, whatever its amounts; whether it converts is read from the
/// rows they leave. Vector `cover-before-enter-exact`: three longs outside; alice's `poke`
/// covers two; bob is still outside. Her entry brings the pool's own two rows, EXACTLY in
/// proportion as the action finds them. THE RULE: K1 covers bob first (576,321 base for
/// 56,970,260 quote, penalty 576, reward 288 to her), then the amounts are a conversion on
/// the rows the cover left: 28,488,090 quote sold for 288,273 base, fee 28,489, 434 quote
/// returned; five transfers, the cover's two first. The second exact entry: nobody outside,
/// nothing converted, three transfers.
/// PLANTED (EnterPoolNoCovers, the rule before): the exact entry makes no cover and converts
/// nothing; bob is never covered. The vector fails at that step, and THE STEP CHECK names it:
/// the action's transfers do not begin with those of its clock step and covers.
#[test]
fn an_entry_with_exact_amounts_makes_its_covers_first() {
    let name = "cover-before-enter-exact";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (first, second) = (n - 3, n - 2);
    assert_eq!(v["steps"][n - 4]["action"], "poke");
    assert_eq!(refused(&v, n - 1), "nothing to cover");
    assert!(exact_on_its_rows(name, first) && exact_on_its_rows(name, second));
    assert_eq!(outside_of(&at(name, first, Faults::NONE)), ["bob"]);
    let (after, out) = played(name, first, Faults::NONE).unwrap();
    assert!(outside_of(&after).is_empty());
    assert_eq!(
        steps_of(&out),
        [("bob".to_string(), 576_321, 56_970_260, 576, 288)]
    );
    assert_eq!(
        entered(&out),
        (
            [999_999_363, 1_005_798_719, 99_425_630_768],
            [0, 28_488_090, 288_273, 0, 28_489, 0, 0, 434]
        )
    );
    assert_eq!(
        transfers(&v, first),
        [
            t("ex.bob.17.1", "ex.ex.18.1", 1, "577186"),
            t("ex.bob.17.1", "ex.alice.16.0", 1, "288"),
            t("ex.alice.16.0", "ex.ex.18.1", 1, "1005510446"),
            t("ex.alice.16.0", "ex.ex.18.1", 2, "99454147347"),
            t("ex.ex.0.0", "ex.alice.16.0", 3, "999999363"),
        ]
    );
    assert_eq!(checked(name, first, Faults::NONE), Ok(Ok(())));
    // THE CALLER'S SIDE: with `atLeast` at the shares the two amounts are given where no
    // cover comes first (1,000,000,000: the pool's own count), the entry is `too few
    // shares`, because its own cover moved the rows; nothing stands, bob's cover neither,
    // so the same entry is refused again until another action covers him.
    let tight = |faults: Faults| {
        let mut m = at(name, first, Faults::NONE);
        m.faults = faults;
        let action = Action::EnterPool {
            market: 1,
            base: 1_005_510_446,
            quote: 99_454_147_781,
            at_least: 1_000_000_000,
        };
        let time = v["steps"][first]["time"].as_u64().unwrap() as u32;
        m.step(time, "alice", &action)
            .map(|(_, o)| entered(&o).0[0])
    };
    assert_eq!(tight(Faults::NONE), Err("too few shares".to_string()));
    // The second exact entry: nobody outside, no cover, nothing converted.
    let (_, out) = played(name, second, Faults::NONE).unwrap();
    assert!(steps_of(&out).is_empty());
    assert_eq!(
        entered(&out),
        ([1_999_999_363, 2_011_598_078, 198_851_324_869], [0; 8])
    );
    assert_eq!(out.transfers.len(), 3);
    // PLANTED (EnterPoolNoCovers): no cover, nothing converted: bob is never covered. (He
    // is inside his line after it all the same: her entry made the pool twice as deep.)
    let planted = Faults::one(Fault::EnterPoolNoCovers);
    let (after, out) = played(name, first, planted).unwrap();
    assert!(outside_of(&after).is_empty());
    assert!(steps_of(&out).is_empty());
    assert_eq!(
        entered(&out),
        ([1_000_000_000, 1_005_510_446, 99_454_147_781], [0; 8])
    );
    assert_eq!(tight(planted), Ok(1_000_000_000));
    assert_eq!(
        checked(name, first, planted),
        Ok(Err(
            "4: an entry's transfers do not begin with those of its clock step and covers (2 of them, in 1 cover steps)"
                .to_string()
        ))
    );
    // The vector's runner holds every step to the step check: it names the step.
    match vector::check(&file(name), planted) {
        Err(vector::Trouble::Invariant(step, text)) => assert_eq!(
            (step, text.as_str()),
            (first, "4: an entry's transfers do not begin with those of its clock step and covers (2 of them, in 1 cover steps)")
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// THE SAME RULE PAST THE COVER BOUND. Vector `cover-before-enter-exact-crowd`: five longs
/// outside; alice's `poke` covers two; bob, erin and frank are still outside. Her exact
/// entry's K1 covers erin and frank (two steps an action). Somebody is still outside after
/// them, shown apart by a `cover` of two steps on the same state: bob, whom no step reached,
/// and carol, dave and erin again, by a hair (a cover leaves its position nothing to spare,
/// and the next cover's sale moves the pool). So K1a ends the conversion's legs before their
/// first: the entry goes in with no leg, 999,064,676 shares for (1,005,304,033,
/// 99,289,688,663), and 185,855,584 quote are returned. The pool is twice as deep then, and
/// nobody is outside.
/// PLANTED (EnterPoolNoCovers): no cover; all of its amounts go in.
/// PLANTED (HoldSkipped, K1a skipped): the conversion's legs run while they are outside.
#[test]
fn an_exact_entry_past_the_cover_bound_goes_in_with_no_leg() {
    let name = "cover-before-enter-exact-crowd";
    let v = run(name);
    let n = v["steps"].as_array().unwrap().len();
    let (first, second) = (n - 3, n - 1);
    assert_eq!(v["steps"][n - 4]["action"], "poke");
    assert_eq!(refused(&v, n - 2), "nothing to cover");
    assert!(exact_on_its_rows(name, first) && exact_on_its_rows(name, second));
    let sorted = |mut names: Vec<String>| {
        names.sort();
        names
    };
    let before = at(name, first, Faults::NONE);
    assert_eq!(sorted(outside_of(&before)), ["bob", "erin", "frank"]);
    // Two cover steps on that state leave bob outside.
    let time = v["steps"][first]["time"].as_u64().unwrap() as u32;
    let two = Action::Two(ex_model::stage2::Action2::Cover { market: 1, max: 2 });
    let (covered, steps) = before.step(time, "gail", &two).unwrap();
    let k1 = [
        ("erin".to_string(), 467_601, 46_247_060, 467, 233),
        ("frank".to_string(), 472_152, 46_653_555, 472, 236),
    ];
    assert_eq!(steps_of(&steps), k1);
    assert_eq!(
        sorted(outside_of(&covered)),
        ["bob", "carol", "dave", "erin"]
    );
    // The entry: the same two covers, then no leg.
    let (after, out) = played(name, first, Faults::NONE).unwrap();
    assert_eq!(steps_of(&out), k1);
    assert_eq!(
        entered(&out),
        (
            [999_064_676, 1_005_304_033, 99_289_688_663],
            [0, 0, 0, 0, 0, 0, 0, 185_855_584]
        )
    );
    assert_eq!(out.transfers.len(), 7);
    assert!(waits_of(&out).is_empty());
    assert!(outside_of(&after).is_empty());
    assert_eq!(checked(name, first, Faults::NONE), Ok(Ok(())));
    // The next exact entry: nobody outside, nothing converted.
    let (_, out) = played(name, second, Faults::NONE).unwrap();
    assert!(steps_of(&out).is_empty());
    assert_eq!(entered(&out).1, [0; 8]);
    // PLANTED (EnterPoolNoCovers): no cover, and all of the amounts go in.
    let planted = Faults::one(Fault::EnterPoolNoCovers);
    let (_, out) = played(name, first, planted).unwrap();
    assert!(steps_of(&out).is_empty());
    assert_eq!(
        entered(&out),
        ([1_000_000_000, 1_005_304_033, 99_475_544_247], [0; 8])
    );
    assert_eq!(
        checked(name, first, planted),
        Ok(Err(
            "4: an entry's transfers do not begin with those of its clock step and covers (4 of them, in 2 cover steps)"
                .to_string()
        ))
    );
    // PLANTED (HoldSkipped): K1a skipped: the legs run with bob outside.
    let (_, out) = played(name, first, Faults::one(Fault::HoldSkipped)).unwrap();
    assert_eq!(
        entered(&out),
        (
            [999_999_049, 1_005_774_137, 99_429_046_628],
            [0, 46_451_098, 470_104, 0, 46_452, 0, 0, 69]
        )
    );
}

/// THE STEP CHECK'S LINE NO PLAY REACHES (run 5, the coordinator's point 4 of 19 Dec): an
/// entry ACCEPTED where the plain rules refuse its clock step and covers fails the check
/// loudly, by its own words. The engine's own first half IS those rules, so no play reaches
/// the line; a state made by hand with a build that skips the covers does. THE STATE BY
/// HAND: the crowd state with bob outside, and alice's spot row of base put at 100 under the
/// most a row holds: the reward of bob's cover (288, to the sender) does not fit it, so the
/// rules refuse the entry's covers, `overflow`. A build that makes no covers accepts the
/// entry (EnterNoCovers for `enterInProportion`, EnterPoolNoCovers for `enterPool` with
/// exact amounts), and the check says so for both entries.
/// PLANTED IN THE CHECK (CheckEntryRefusedQuiet): the line is a quiet accept again.
#[test]
fn an_entry_accepted_where_its_covers_are_refused_fails_the_check_loudly() {
    let by_hand = |name: &str, step: usize, faults: Faults, action: Option<Action>| {
        let v = file(name);
        let s = &v["steps"][step];
        let mut before = at(name, step, Faults::NONE);
        let row = (ex_model::ledger::Address::spot("alice"), 1);
        before.ledger.rows.get_mut(&row).unwrap().amount = u64::MAX - 100;
        before.faults = faults;
        let action = action
            .unwrap_or_else(|| vector::action(s["action"].as_str().unwrap(), &s["args"]).unwrap());
        let time = s["time"].as_u64().unwrap() as u32;
        let (after, out) = before.step(time, "alice", &action)?;
        Ok::<_, String>(ex_model::check::check_step(
            &before, "alice", &action, &after, &out,
        ))
    };
    let one = Faults::one;
    // Rule 4c: `proportion-enter-crowd`, the entry from base that covers bob first.
    let (crowd, made) = ("proportion-enter-crowd", {
        let n = file("proportion-enter-crowd")["steps"]
            .as_array()
            .unwrap()
            .len();
        n - 3
    });
    assert_eq!(
        by_hand(crowd, made, Faults::NONE, None),
        Err("overflow".to_string())
    );
    let loud = |rule: &str| {
        Ok(Err(format!(
            "{rule}: accepted where its clock step and covers are refused `overflow` (no play reaches this; a state made by hand does)"
        )))
    };
    assert_eq!(
        by_hand(crowd, made, one(Fault::EnterNoCovers), None),
        loud("4c")
    );
    let quiet = one(Fault::EnterNoCovers).with(Fault::CheckEntryRefusedQuiet);
    assert_eq!(by_hand(crowd, made, quiet, None), Ok(Ok(())));
    // Rule 4: `cover-before-enter-exact`, the exact entry that covers bob first.
    let exact = "cover-before-enter-exact";
    let first = file(exact)["steps"].as_array().unwrap().len() - 3;
    assert_eq!(
        by_hand(exact, first, Faults::NONE, None),
        Err("overflow".to_string())
    );
    assert_eq!(
        by_hand(exact, first, one(Fault::EnterPoolNoCovers), None),
        loud("4")
    );
    let quiet = one(Fault::EnterPoolNoCovers).with(Fault::CheckEntryRefusedQuiet);
    assert_eq!(by_hand(exact, first, quiet, None), Ok(Ok(())));
}

/// Rule 4c under stage 2 (run 5, the coordinator's point 4): what an entry in proportion
/// refuses before anything of stage 2 (`no market`, `not this market's token`, `zero amount`)
/// comes before its clock step and covers. A STATE BY HAND, the only kind where they refuse:
/// the state of the test above (`proportion-enter-crowd` with bob outside, alice's spot row
/// of base at 100 under the most a row holds): the reward of bob's cover does not fit the
/// sender's own row, so the entry's covers are `overflow`. (Until 19 Dec the state was a
/// quote pot at the end of a u64, where the clock step itself refused; C4c ended that
/// refusal: such a clock step is accepted and charges none of that interest.)
/// PLANTED (EnterClockBeforeChecks): the clock step and covers first: `overflow` where the
/// rule says `not this market's token` and `zero amount`.
#[test]
fn an_entry_in_proportion_refuses_its_question_before_its_clock_step() {
    let name = "proportion-enter-crowd";
    let v = file(name);
    let step = v["steps"].as_array().unwrap().len() - 3;
    let s = &v["steps"][step];
    let time = s["time"].as_u64().unwrap() as u32;
    let Action::EnterInProportion {
        market: mk,
        token: base,
        amount: some,
        ..
    } = vector::action(s["action"].as_str().unwrap(), &s["args"]).unwrap()
    else {
        panic!("the step is the entry in proportion");
    };
    let ask = |faults: Faults, market: u32, token: u32, amount: u64| {
        let mut m = at(name, step, Faults::NONE);
        let row = (ex_model::ledger::Address::spot("alice"), 1);
        m.ledger.rows.get_mut(&row).unwrap().amount = u64::MAX - 100;
        m.faults = faults;
        let action = Action::EnterInProportion {
            market,
            token,
            amount,
            at_most: u64::MAX,
        };
        m.step(time, "alice", &action).map(|_| ()).unwrap_err()
    };
    let planted = Faults::one(Fault::EnterClockBeforeChecks);
    assert_eq!(ask(Faults::NONE, 99, base, some), "no market");
    assert_eq!(ask(Faults::NONE, mk, 99, some), "not this market's token");
    assert_eq!(ask(Faults::NONE, mk, base, 0), "zero amount");
    assert_eq!(ask(Faults::NONE, mk, base, some), "overflow");
    assert_eq!(ask(planted, mk, 99, some), "overflow");
    assert_eq!(ask(planted, mk, base, 0), "overflow");
}

/// One action as the vectors write it, played on `m`; a refused action leaves `m` as it was.
fn sent(
    m: &mut Model,
    time: u32,
    who: &str,
    name: &str,
    args: serde_json::Value,
) -> Result<ex_model::model::Outcome, String> {
    let action = vector::action(name, &args).unwrap();
    let (next, out) = m.step(time, who, &action)?;
    *m = next;
    Ok(out)
}

/// The same on a copy: what the action would answer, and the state it would leave.
fn would(
    m: &Model,
    time: u32,
    who: &str,
    name: &str,
    args: serde_json::Value,
) -> Result<(Model, ex_model::model::Outcome), String> {
    let mut next = m.clone();
    sent(&mut next, time, who, name, args).map(|out| (next, out))
}

/// The time dave's claims are made at: the third thirty-day clock step of the scenario.
const EMPTIED_AT: u32 = 7_777_621;

/// THE SCENARIO OF `an_emptied_pool_row_does_not_stop_the_market` (and of the vector
/// `due-cover-excess`), BY ACTIONS ONLY, up to dave's
/// claim for order 2 (`emptied` false: the POOL row then holds 400,123,230 quote) or to the
/// row brought to 12 atoms (`emptied` true). The market of `lend-earn-pool-lent-out`, its
/// first eight steps as they are (alice's pool of 1,000,000,000 base at 100; dave's two lend
/// bids at 99, 150,000,000 base each; bob's long on 300,000,000 base of collateral; carol's
/// spot sale that brings the price back). Then:
/// - CAROL'S SMALL POSITION, opened while a borrow is still possible: 2,000,000 base to her
///   margin row; a margin buy of 100,000 base, which borrows 10,011,003 quote (M4: a borrow
///   is at least `min_debt_ppm` of the reserve, about 10,000,000 here); she repays 9,911,004
///   with a deposit and takes 2,083,000 base out: she owes 100,002 quote on 17,000 base (her
///   line asks about 5,110).
/// - The lent-out state as in the vector: alice asks to leave with 999,000,000 shares, the
///   queue pays her to the debt limit and she claims; three clock steps thirty days apart at
///   500% a year. Carol owes 280,925 and is inside her line; nobody is outside.
/// - DAVE EMPTIES THE ROW (one account, two actions after his claim for order 2): the row
///   holds 400,123,230 and his claim for order 1 is 843,746,303. `enterInProportion` of
///   443,623,112 quote pays in 443,623,085 (and 3,617,395 base): the row holds 843,746,315.
///   His `claim` for order 1 is paid 843,746,303: THE ROW HOLDS 12 ATOMS.
fn pool_row_scenario(emptied: bool) -> Model {
    use serde_json::json;
    let any_buy = json!({ "quote": "18446744073709551615", "base": "1" });
    // (19 Dec, ruling C (3): THE STATE IS MADE UNDER THE DEBT LIMIT AS IT WAS READ BEFORE, of
    // the pool's whole reserve (`DebtLimitOfReserve`, planted while this script runs and
    // taken off at its end): its slices leave the quote reserve 2,101 atoms lower than the
    // rules as built do, and the script's amounts were chosen to all but empty THAT row.
    // Every step the tests make on the state runs the rules as built. With the rules as
    // built throughout, the row is 400,125,331 before dave's entry and no entry amount
    // leaves it under the 51 atoms the tests' later steps need.)
    let mut m = at(
        "lend-earn-pool-lent-out",
        8,
        Faults::one(Fault::DebtLimitOfReserve),
    );
    m.faults = Faults::one(Fault::DebtLimitOfReserve);
    let steps = [
        (
            1008,
            "carol",
            "openMargin",
            json!({ "market": 1, "token": 1 }),
        ),
        (
            1009,
            "carol",
            "openMargin",
            json!({ "market": 1, "token": 2 }),
        ),
        (
            1010,
            "carol",
            "toMargin",
            json!({ "market": 1, "token": 1, "amount": "2000000" }),
        ),
        (
            1011,
            "carol",
            "take",
            json!({ "market": 1, "mode": 1, "side": 0, "amount": "100000",
                "worstPrice": any_buy, "atLeast": "0" }),
        ),
        (
            1012,
            "carol",
            "toMargin",
            json!({ "market": 1, "token": 2, "amount": "9911004" }),
        ),
        (
            1013,
            "carol",
            "toSpot",
            json!({ "market": 1, "token": 1, "amount": "2083000" }),
        ),
        (
            1020,
            "alice",
            "exitPool",
            json!({ "market": 1, "shares": "999000000",
                "atLeast": { "base": "0", "quote": "0" } }),
        ),
        (1620, "carol", "poke", json!({ "market": 1 })),
        (1621, "alice", "claimExit", json!({ "market": 1 })),
        (2_593_621, "alice", "poke", json!({ "market": 1 })),
        (5_185_621, "alice", "poke", json!({ "market": 1 })),
        (EMPTIED_AT, "alice", "poke", json!({ "market": 1 })),
        (EMPTIED_AT, "dave", "claim", json!({ "order": "2" })),
    ];
    for (time, who, name, args) in steps {
        sent(&mut m, time, who, name, args).unwrap_or_else(|e| panic!("{who} {name}: {e}"));
    }
    if emptied {
        let entry = sent(
            &mut m,
            EMPTIED_AT,
            "dave",
            "enterInProportion",
            json!({ "market": 1, "token": 2, "amount": "443623112",
                "atMost": "18446744073709551615" }),
        )
        .unwrap();
        let Answer::Enter(e) = entry.result else {
            panic!("an entry's answer")
        };
        assert_eq!((e.paid_in.base, e.paid_in.quote), (3_617_395, 443_623_085));
        let paid = sent(&mut m, EMPTIED_AT, "dave", "claim", json!({ "order": "1" })).unwrap();
        assert_eq!(paid.transfers[0].amount, 843_746_303);
    }
    m.faults = Faults::NONE;
    m
}

/// THE POOL ROW EMPTIED ON PURPOSE NO LONGER STOPS THE MARKET (19 Dec; the coordinator's
/// (iii), which this test first pinned as a fault of the rules as built, and (iv), which
/// turned it: "no action fails because the POOL row cannot make a payment that is not the
/// action's purpose").
///
/// K4's EXCESS (what a cover step raised over the debt; under one base atom's price, here 0
/// to about 100 quote atoms) is paid POOL -> MARGIN when the row holds it and is otherwise
/// OWED to the covered account, its "due from the pool" (`due[t]`, claimed by `claimDue`).
/// `pool_row_scenario` reaches, by actions only, a row of 12 atoms beside a position
/// (carol's: 280,925 owed on 17,000 base) that interest alone takes outside its line
/// 1,084,428 s later and whose cover is its whole debt. From then on:
/// - every poke covers her: of every tenth second of the next 20,000 s the excess is 12
///   atoms or less and is paid in 242, and is left owed in 1,758;
/// - past the market's `accrueMax` (thirty days) the excess is 51 every time: owed, and
///   every action of the market that makes its clock step is accepted or refused by its
///   OWN rule's words;
/// - she claims the 51 once the row holds them (a repayment of bob's).
/// PLANTED (`ExcessUntested`: the excess sent without asking, the rule before): THE STOP
/// RETURNS. The same pokes and the same actions are refused `fault: row`, the model's alarm
/// for a transfer of `ex` the ledger refuses that is not the sender's own payment (in a
/// service: Tokens' `insufficient funds`), and nothing `ex` offers ends it.
/// `payBack`'s excess is sent as before and cannot fail: its sale's pool leg is bounded by
/// 9b (`R >= SD`), so in this state it is filled at dave's level, whose tokens enter the
/// row first.
#[test]
fn an_emptied_pool_row_does_not_stop_the_market() {
    use serde_json::json;
    let row = |m: &Model| m.ledger.balance(&ex_model::Address::pool(1), 2);
    let poke = || json!({ "market": 1 });
    let owes = |m: &Model, who: &str| {
        m.s2.positions
            .get(&(who.to_string(), 1))
            .map_or(0, |p| m.debt(1, 1, p.ds[1]))
    };
    let due = |m: &Model, who: &str| {
        m.s2.positions
            .get(&(who.to_string(), 1))
            .map_or(0, |p| p.due[1])
    };
    let amounts =
        |out: &ex_model::model::Outcome| out.transfers.iter().map(|x| x.amount).collect::<Vec<_>>();
    const ALARM: &str = "fault: row";

    // Before dave's entry and second claim: the row holds 400,123,230, 443,623,073 short of
    // his claim for order 1.
    let full = pool_row_scenario(false);
    assert_eq!(
        (row(&full), full.interest_of(1)),
        (400_123_230, 843_746_303)
    );
    // After them: 12 atoms. Carol owes 280,925 on 17,000 base and is inside; nobody is
    // outside: a poke moves nothing and there is nothing to cover.
    let m = pool_row_scenario(true);
    assert_eq!(row(&m), 12);
    let carol = m.s2.positions[&("carol".to_string(), 1)].clone();
    assert_eq!((carol.held, owes(&m, "carol")), ([17_000, 0], 280_925));
    assert!(m.inside_position(1, &carol));
    let (_, quiet) = would(&m, EMPTIED_AT, "alice", "poke", poke()).unwrap();
    assert!(quiet.transfers.is_empty() && quiet.more.covers.is_empty());
    assert_eq!(
        would(
            &m,
            EMPTIED_AT,
            "alice",
            "cover",
            json!({ "market": 1, "max": 8 })
        )
        .unwrap_err(),
        "nothing to cover"
    );
    // The rule before, planted: the excess is sent without asking.
    let mut planted = m.clone();
    planted.faults = Faults::one(Fault::ExcessUntested);

    // INTEREST ALONE TAKES CAROL OUTSIDE 1,084,428 s on: the second before, a poke covers
    // nobody. From then on the clock's cover is of her whole debt. Of every tenth second of
    // the 20,000 s that follow: the excess is 12 atoms or less and is PAID in 242; in the
    // other 1,758 it is OWED and the poke is accepted all the same. Planted: those 1,758
    // are refused.
    let poked = vector::action("poke", &poke()).unwrap();
    let covers = |m: &Model, after: u32| {
        m.step(EMPTIED_AT + after, "alice", &poked)
            .map(|(next, out)| (out.more.covers.len(), due(&next, "carol")))
    };
    assert_eq!(covers(&m, 1_084_427), Ok((0, 0)));
    assert_eq!(covers(&m, 1_084_428).map(|c| c.0), Ok(1));
    let (mut paid, mut owed, mut stopped_before) = (0, 0, 0);
    for after in (1_084_428..1_104_428).step_by(10) {
        match covers(&m, after) {
            Ok((1, 0)) => {
                paid += 1;
                assert_eq!(covers(&planted, after), Ok((1, 0)), "{after} s on");
            }
            Ok((1, _)) => {
                owed += 1;
                assert_eq!(
                    covers(&planted, after),
                    Err(ALARM.to_string()),
                    "{after} s on"
                );
                stopped_before += 1;
            }
            other => panic!("{after} s on: {other:?}"),
        }
    }
    assert_eq!((paid, owed, stopped_before), (242, 1_758, 1_758));
    // 1,084,472 s on the sale of 3,298 base raises her debt to the atom: no excess.
    let (after, out) = would(&m, EMPTIED_AT + 1_084_472, "alice", "poke", poke()).unwrap();
    assert_eq!(
        (
            amounts(&out),
            row(&after),
            owes(&after, "carol"),
            due(&after, "carol")
        ),
        (vec![3_298, 1], 12, 0, 0)
    );
    // One second later the debt is an atom more, the sale one base atom more, and the
    // excess of 99 is over what the row holds: NOTHING of it is sent, she is covered whole
    // and is due 99; her holding of the token is not raised; the row is as it was. The
    // step check passes and "no default" holds. Planted: refused.
    let at_99 = EMPTIED_AT + 1_084_473;
    let (after, out) = would(&m, at_99, "alice", "poke", poke()).unwrap();
    assert_eq!(
        (
            amounts(&out),
            row(&after),
            owes(&after, "carol"),
            due(&after, "carol")
        ),
        (vec![3_299, 1], 12, 0, 99)
    );
    let hers = &after.s2.positions[&("carol".to_string(), 1)];
    assert_eq!((hers.held[1], after.s2.markets[&1].debt[1].due), (0, 99));
    check_invariants(&m, "alice", &poked, &after, &out).unwrap();
    ex_model::check2::no_default(&after).unwrap();
    assert_eq!(
        would(&planted, at_99, "alice", "poke", poke()).unwrap_err(),
        ALARM
    );
    // 20,011 s after that the excess is 8 atoms: paid as ever, the row is left with 4.
    let (after, out) = would(&m, EMPTIED_AT + 1_104_484, "alice", "poke", poke()).unwrap();
    assert_eq!(
        (amounts(&out), row(&after), due(&after, "carol")),
        (vec![3_307, 8, 1], 4, 0)
    );
    assert_eq!(
        (
            out.transfers[1].token,
            &out.transfers[1].from,
            &out.transfers[1].to
        ),
        (
            2,
            &ex_model::Address::pool(1),
            &ex_model::Address::margin("carol", 1)
        )
    );

    // THIRTY DAYS ON (the market's `accrueMax`), and at any time after it: the excess is 51
    // every time; she is covered and due 51. Planted: refused for good.
    let stopped = EMPTIED_AT + 2_592_000;
    for later in [0, 1, 86_400, 31_536_000, 5 * 31_536_000] {
        let (after, out) = would(&m, stopped + later, "alice", "poke", poke()).unwrap();
        assert_eq!(
            (
                amounts(&out),
                row(&after),
                owes(&after, "carol"),
                due(&after, "carol")
            ),
            (vec![3_970, 1], 12, 0, 51),
            "{later} s later"
        );
        assert_eq!(
            would(&planted, stopped + later, "alice", "poke", poke()).unwrap_err(),
            ALARM,
            "{later} s later"
        );
    }
    // (On the state before dave's entry and claim the excess is 43 and the same poke sends
    // it out of a row that holds it.)
    let (after, out) = would(&full, stopped, "alice", "poke", poke()).unwrap();
    assert_eq!(
        (
            amounts(&out),
            row(&full) - row(&after),
            owes(&after, "carol"),
            due(&after, "carol")
        ),
        (vec![3_970, 43, 1], 43, 0, 0)
    );

    // EVERY ACTION OF THE MARKET THAT MAKES ITS CLOCK STEP GOES ON: accepted, or refused by
    // its own rule's words (the text beside it). Planted: every one is refused alike.
    let any_buy = json!({ "quote": "18446744073709551615", "base": "1" });
    let any_sell = json!({ "quote": "1", "base": "18446744073709551615" });
    let take = |mode: u8, side: u8, price: &serde_json::Value| {
        json!({ "market": 1, "mode": mode, "side": side, "amount": "1000",
            "worstPrice": price, "atLeast": "0" })
    };
    let order = |side: u8, amount: &str, quote: &str, kind: u8| {
        json!({ "order": { "market": 1, "mode": 0, "side": side, "amount": amount,
            "limit": { "quote": quote, "base": "8" }, "kind": kind } })
    };
    let margin = |token: u8, amount: &str| json!({ "market": 1, "token": token, "amount": amount });
    let listed = [
        ("alice", "poke", poke()),
        ("alice", "take", take(0, 0, &any_buy)),
        ("alice", "take", take(0, 1, &any_sell)),
        ("bob", "take", take(1, 0, &any_buy)),
        // An order that rests, one that crosses, a lend order.
        ("alice", "placeLimit", order(1, "1000", "1040", 0)),
        ("alice", "placeLimit", order(0, "1000", "1040", 0)),
        ("alice", "placeLimit", order(0, "1000000", "792", 2)),
        (
            "alice",
            "enterPool",
            json!({ "market": 1, "base": "1000", "quote": "122650", "atLeast": "0" }),
        ),
        (
            "alice",
            "enterInProportion",
            json!({ "market": 1, "token": 2, "amount": "1000000",
                "atMost": "18446744073709551615" }),
        ),
        (
            "bob",
            "payBack",
            json!({ "market": 1, "amount": "1000000", "worstPrice": any_sell }),
        ),
        (
            "carol",
            "payBack",
            json!({ "market": 1, "amount": "1000", "worstPrice": any_sell }),
        ),
        ("alice", "cover", json!({ "market": 1, "max": 8 })),
        ("dave", "cancel", json!({ "order": "1" })),
        ("dave", "cancelAll", json!({ "market": 1 })),
        ("dave", "claim", json!({ "order": "1" })),
        ("dave", "giveNotice", json!({ "order": "1" })),
        ("alice", "claimExit", json!({ "market": 1 })),
        ("alice", "cancelExit", json!({ "market": 1 })),
        (
            "dave",
            "exitPool",
            json!({ "market": 1, "shares": "1000", "atLeast": { "base": "0", "quote": "0" } }),
        ),
        // Carol's own way out through `ex`: more collateral, a repayment of all she owes.
        ("carol", "toMargin", margin(1, "100000")),
        ("carol", "toMargin", margin(2, "500000")),
        ("carol", "credit", json!({ "market": 1 })),
        // Bob's repayment, which would put tokens into the row.
        ("bob", "toMargin", margin(2, "1000000")),
        ("bob", "toMargin", margin(1, "1000")),
        ("bob", "toSpot", margin(1, "1000")),
        ("bob", "withdrawMargin", margin(1, "1000")),
        ("bob", "credit", json!({ "market": 1 })),
    ];
    // The words of the action's own rule, beside each (None: accepted). Bob's margin take
    // would borrow 100,096 quote of a row that holds 12 (rule 9m: the borrow is its means);
    // carol's `payBack` finds nothing owed once its clock step's cover repaid her whole
    // debt (refused, so the cover does not stand either); dave's `claim` has nothing else
    // to do (order 1 stays on the book); his notice and alice's exit claim have no object.
    let own_words = [
        None,
        None,
        None,
        Some("pool is lent out"),
        None,
        None,
        None,
        None,
        None,
        None,
        Some("nothing owed"),
        None,
        None,
        None,
        Some("pool is lent out"),
        Some("not needed"),
        Some("nothing to claim"),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    ];
    // PLANTED (BorrowRowUnasked): bob's take sends the borrow unasked and the ledger
    // refuses it: the alarm, where the rule says `pool is lent out`.
    let mut unasked = m.clone();
    unasked.faults = Faults::one(Fault::BorrowRowUnasked);
    assert_eq!(
        would(&unasked, stopped, "bob", "take", take(1, 0, &any_buy)).map(|_| ()),
        Err(ALARM.to_string())
    );
    assert_eq!(listed.len(), own_words.len());
    for ((who, name, args), words) in listed.into_iter().zip(own_words) {
        let got = would(&m, stopped, who, name, args.clone()).map(|_| ());
        println!("{who} {name}: {got:?}");
        assert_eq!(got.err().as_deref(), words, "{who} {name}");
        assert_eq!(
            would(&planted, stopped, who, name, args).map(|_| ()),
            Err(ALARM.to_string()),
            "{who} {name}, planted"
        );
    }
    // The owner's `setParams` of the market makes its clock step too.
    let mut params = m.s2.markets[&1].params;
    params.min_debt_ppm = 1;
    let set = Action::Two(ex_model::stage2::Action2::SetParams { market: 1, params });
    assert!(m.step(stopped, "ex", &set).is_ok());
    assert_eq!(planted.step(stopped, "ex", &set).unwrap_err(), ALARM);

    // SHE CLAIMS WHAT SHE IS DUE once the row holds it: `pool is lent out` while it holds
    // 12; after a repayment of bob's she is paid the 51, POOL -> SPOT, and nothing is due.
    let mut later = m.clone();
    sent(&mut later, stopped, "alice", "poke", poke()).unwrap();
    assert_eq!(
        would(&later, stopped, "carol", "claimDue", poke()).unwrap_err(),
        "pool is lent out"
    );
    sent(&mut later, stopped, "bob", "toMargin", margin(2, "1000")).unwrap();
    let claimed = sent(&mut later, stopped, "carol", "claimDue", poke()).unwrap();
    assert_eq!(amounts(&claimed), vec![51]);
    assert_eq!(
        (&claimed.transfers[0].from, &claimed.transfers[0].to),
        (
            &ex_model::Address::pool(1),
            &ex_model::Address::spot("carol")
        )
    );
    assert_eq!(
        (due(&later, "carol"), later.s2.markets[&1].debt[1].due),
        (0, 0)
    );
    assert_eq!(
        would(&later, stopped, "carol", "claimDue", poke()).unwrap_err(),
        "nothing to claim"
    );

    // AN EXCESS THE ROW HOLDS IS PAID AS EVER. Nobody may deposit into the POOL row itself;
    // a Tokens deposit of 100 quote atoms into carol's margin row, at once or five years
    // later: the next poke counts them as her repayment (the row holds 112), covers what
    // she still owes by a sale of 3,969 base and SENDS the excess of 51: the row is left
    // with 61 and nothing is due. The clock step charged thirty days in both.
    let deposit = |to: &str, amount: &str| json!({ "token": 2, "from": "ex.alice.16.0", "to": to, "amount": amount });
    assert_eq!(
        would(
            &m,
            stopped,
            "alice",
            "tokens.transfer",
            deposit("ex.ex.18.1", "100")
        )
        .unwrap_err(),
        "NoDeposits"
    );
    let mut debts = Vec::new();
    for later in [0, 5 * 31_536_000] {
        let time = stopped + later;
        let (carols, _) = would(
            &m,
            time,
            "alice",
            "tokens.transfer",
            deposit("ex.carol.17.1", "100"),
        )
        .unwrap();
        let action = vector::action("poke", &poke()).unwrap();
        let (after, out) = carols.step(time, "alice", &action).unwrap();
        assert_eq!(amounts(&out), vec![100, 3_969, 51, 1], "{later} s later");
        assert_eq!(
            (row(&after), owes(&after, "carol"), due(&after, "carol")),
            (61, 0, 0)
        );
        // Nothing is booked, no event 19, "no default" holds, the step check passes.
        assert!(out.more.losses.is_empty());
        assert!(!out
            .more
            .events
            .iter()
            .any(|e| matches!(e, ex_model::stage2::Event2::CoverShort { .. })));
        ex_model::check2::no_default(&after).unwrap();
        check_invariants(&carols, "alice", &action, &after, &out).unwrap();
        debts.push(after.s2.markets[&1].debt[1].sd);
    }
    assert_eq!(debts, vec![4_928_952_585, 4_928_952_585]);

    // `payBack`'s OWN EXCESS CANNOT FAIL. Carol repays all she owes by a sale while the row
    // holds 12: 9b lets the pool pay out no quote here, the sale is filled at dave's level,
    // whose 280,962 enter the row first, and the excess of 37 is paid out of them.
    let (after, out) = would(
        &m,
        EMPTIED_AT,
        "carol",
        "payBack",
        json!({ "market": 1, "amount": "1000000000", "worstPrice": any_sell }),
    )
    .unwrap();
    assert_eq!(amounts(&out), vec![280_962, 2_838, 3, 37]);
    assert_eq!((row(&after), owes(&after, "carol")), (12 + 280_925, 0));
}

/// THE CLOCK STEP NEVER REFUSES FOR A FIGURE THAT DOES NOT FIT (19 Dec, the coordinator at C4).
/// TWO STATES SET BY HAND, WHICH NO PLAY REACHES (a figure at 2^64 - 1 needs a token whose
/// supply is over 2^63 atoms, or a debt carried to several times the supply): the lent-out
/// market of `pool_row_scenario(false)` with (a) the quote pot, (b) `OWED[quote]` raised to
/// 2^64 - 1; `LOST[quote]` is raised by as much, so that I1' holds in the state as set. An
/// hour later a poke would charge the quote's interest. THE RULE: the poke is accepted, NONE
/// of that interest is charged (`SD`, the pot, `OWED` and `A` stand), the model's measure
/// `forgone` has the amount, every sum of the state check holds, and the STEP check fails the
/// step by name (a stream that reached it would stop there).
/// PLANTED (ClockFigureUnchecked, the rule before): the poke is `overflow`.
/// PLANTED (InterestHalfCharged): accepted, and the sums are broken (I1').
#[test]
fn the_clock_step_never_refuses_for_a_figure_that_does_not_fit() {
    use serde_json::json;
    let poke = || json!({ "market": 1 });
    let at = EMPTIED_AT + 3_600;
    let honest = pool_row_scenario(false);
    // The same poke on the state as played: the interest is charged whole.
    let (charged, out) = would(&honest, at, "alice", "poke", poke()).unwrap();
    let interest = charged.s2.markets[&1].debt[1].sd - honest.s2.markets[&1].debt[1].sd;
    assert!(interest > 1_000 && out.more.unfit.is_empty() && out.more.forgone.is_empty());
    assert_eq!(interest, 1_994_074);
    assert!(charged.markets[&1].fy > honest.markets[&1].fy);
    assert!(charged.s2.markets[&1].debt[1].owed > honest.s2.markets[&1].debt[1].owed);
    for owed_at_limit in [false, true] {
        let mut m = honest.clone();
        let raised = if owed_at_limit {
            let d = &mut m.s2.markets.get_mut(&1).unwrap().debt[1];
            std::mem::replace(&mut d.owed, u64::MAX) ^ u64::MAX
        } else {
            let pool = m.markets.get_mut(&1).unwrap();
            std::mem::replace(&mut pool.fy, u64::MAX) ^ u64::MAX
        };
        m.s2.markets.get_mut(&1).unwrap().debt[1].lost += raised;
        check_invariants_of(&m).unwrap();
        let (after, out) = would(&m, at, "alice", "poke", poke()).unwrap();
        let (was, now) = (&m.s2.markets[&1].debt[1], &after.s2.markets[&1].debt[1]);
        assert_eq!(
            (now.sd, now.owed, now.a, after.markets[&1].fy),
            (was.sd, was.owed, was.a, m.markets[&1].fy),
            "owed at its limit: {owed_at_limit}"
        );
        assert_eq!(out.more.unfit, vec![(1, 1, interest)]);
        assert_eq!(out.more.forgone, vec![(1, 1, interest)]);
        assert_eq!(after.s2.markets[&1].time, at);
        check_invariants_of(&after).unwrap();
        let action = ex_model::vector::action("poke", &poke()).unwrap();
        let said = ex_model::check::check_step(&m, "alice", &action, &after, &out).unwrap_err();
        assert!(
            said.starts_with(&format!(
                "C4: market 1 token 1: {interest} of interest was not charged"
            )),
            "{said}"
        );
        // The base token's interest is judged on its own (nothing is owed of base here).
        assert_eq!(now.rate, charged.s2.markets[&1].debt[1].rate);
        let mut planted = m.clone();
        planted.faults = Faults::one(Fault::ClockFigureUnchecked);
        assert_eq!(
            would(&planted, at, "alice", "poke", poke()).map(|_| ()),
            Err("overflow".to_string())
        );
        planted.faults = Faults::one(Fault::InterestHalfCharged);
        let (half, _) = would(&planted, at, "alice", "poke", poke()).unwrap();
        assert_eq!(half.s2.markets[&1].debt[1].sd, was.sd + interest);
        let sums = check_invariants_of(&half).unwrap_err();
        assert!(sums.contains("I1"), "{sums}");
    }
}

/// AN EXCESS THAT DOES NOT FIT `DUE` STAYS IN THE RESERVE (19 Dec, the coordinator's ruling of
/// C4 applied to K4: never a refusal inside K1). A STATE SET BY HAND, WHICH NO PLAY REACHES:
/// the emptied market of `pool_row_scenario(true)` with `DUE[quote]` and carol's own figure at
/// 2^64 - 1 (and `LOST[quote]` raised by as much, so that I1' and I19 hold in the state as
/// set). At +1,084,473 the poke covers carol and her excess of 99 can neither be paid (the row
/// holds 12) nor be added to what she is owed. THE RULE: the cover step is made, her debt is
/// repaid whole, `DUE` and her figure stand, and the 99 stay in the quote reserve; the sums
/// hold; the STEP check fails the step by name.
/// PLANTED (ExcessFitUnasked): the poke is `overflow`. (ExcessKeptDropped): I1'.
#[test]
fn an_excess_that_does_not_fit_stays_in_the_reserve() {
    use serde_json::json;
    let poke = || json!({ "market": 1 });
    let at = EMPTIED_AT + 1_084_473;
    let played = pool_row_scenario(true);
    let carol = ("carol".to_string(), 1);
    // As played: 99 owed to carol.
    let (owed, out) = would(&played, at, "alice", "poke", poke()).unwrap();
    assert_eq!(
        (
            owed.s2.positions[&carol].due,
            owed.s2.markets[&1].debt[1].due
        ),
        ([0, 99], 99)
    );
    assert!(out.more.kept.is_empty());
    let mut m = played.clone();
    m.s2.positions.get_mut(&carol).unwrap().due[1] = u64::MAX;
    {
        let d = &mut m.s2.markets.get_mut(&1).unwrap().debt[1];
        d.due = u64::MAX;
        d.lost += u64::MAX;
    }
    check_invariants_of(&m).unwrap();
    let (after, out) = would(&m, at, "alice", "poke", poke()).unwrap();
    let p = &after.s2.positions[&carol];
    assert_eq!((p.ds, p.due, p.held[1]), ([0, 0], [0, u64::MAX], 0));
    assert_eq!(after.s2.markets[&1].debt[1].due, u64::MAX);
    assert_eq!(after.markets[&1].y, owed.markets[&1].y + 99);
    assert_eq!(after.markets[&1].x, owed.markets[&1].x);
    assert_eq!(out.more.kept, vec![("carol".to_string(), 1, 1, 99)]);
    assert_eq!(
        out.transfers.iter().map(|x| x.amount).collect::<Vec<_>>(),
        vec![3_299, 1]
    );
    check_invariants_of(&after).unwrap();
    let action = ex_model::vector::action("poke", &poke()).unwrap();
    let said = ex_model::check::check_step(&m, "alice", &action, &after, &out).unwrap_err();
    assert!(
        said.starts_with("K4: carol market 1 token 1: an excess of 99 did not fit"),
        "{said}"
    );
    let mut planted = m.clone();
    planted.faults = Faults::one(Fault::ExcessFitUnasked);
    assert_eq!(
        would(&planted, at, "alice", "poke", poke()).map(|_| ()),
        Err("overflow".to_string())
    );
    planted.faults = Faults::one(Fault::ExcessKeptDropped);
    let (dropped, _) = would(&planted, at, "alice", "poke", poke()).unwrap();
    assert_eq!(dropped.markets[&1].y, owed.markets[&1].y);
    let sums = check_invariants_of(&dropped).unwrap_err();
    assert!(sums.contains("I1"), "{sums}");
}

// ---------------------------------------------------------------------------------------
// THE FAR-LEVEL PLAY (run 5, 19 Dec; the audit's item 2). Everything below is played BY
// ACTIONS unless a line says BY HAND. The play found booked losses; the coordinator's rulings
// A, B and D (a cover and the book's levels) are BUILT and held here with their plants, and
// RULING C (an exit slice is cut where I16 still holds; M3, I16 and the debt limit read the
// reserve above its floor; K1 follows a slice that paid) is BUILT: the play's two states are
// no longer reached by actions, and where a test needs one it is made under the rules before
// the ruling (`far::before_ruling_c`) and says so.
// ---------------------------------------------------------------------------------------
mod far {
    use ex_model::fault::{Fault, Faults};
    use ex_model::ledger::{flags, terms};
    use ex_model::model::{Action, OrderInput};
    use ex_model::stage2::{Action2, CoverLeg, Position};
    use ex_model::{Address, Ledger, Model, Outcome, Pair, Ratio, Token};

    pub const BASE: u32 = 1;
    pub const QUOTE: u32 = 2;
    pub const MK: u32 = 1;
    pub const BUY: u8 = 0;
    pub const SELL: u8 = 1;
    /// The grid's top, (1023, 54): 1023 * 2^54 quote atoms a base atom.
    pub const TOP: u64 = 18_428_729_675_200_069_632;

    /// A market made by actions: `lp` creates it, `ex` opens every part, everybody in
    /// `funds` (name, base, quote on the spot row) opens both margin rows.
    pub struct W {
        pub m: Model,
        pub now: u32,
    }

    impl W {
        pub fn new(bp: u8, qp: u8, x: u64, y: u64, fee: u32, funds: &[(&str, u64, u64)]) -> W {
            let mut ledger = Ledger::default();
            for (id, precision) in [(BASE, bp), (QUOTE, qp)] {
                ledger.tokens.insert(
                    id,
                    Token {
                        precision,
                        flags: flags::LISTABLE,
                        may_proxy: 0,
                        issuer: "issuer".into(),
                        supply: 0,
                        denies_ex: false,
                    },
                );
                ledger.accepted.insert(id);
            }
            for (who, base, quote) in funds {
                ledger.fund(&Address::spot(who), BASE, *base, terms::SPOT);
                ledger.fund(&Address::spot(who), QUOTE, *quote, terms::SPOT);
            }
            let mut m = Model::new(ledger);
            m.apply(
                1,
                "lp",
                &Action::CreateMarket {
                    base: BASE,
                    quote: QUOTE,
                    base_amount: x,
                    quote_amount: y,
                    fee_ppm: fee,
                },
            )
            .expect("the market");
            m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 63 }))
                .expect("the parts");
            let mut w = W { m, now: 1 };
            for (who, _, _) in funds {
                for token in [BASE, QUOTE] {
                    w.ok(who, Action::Two(Action2::OpenMargin { market: MK, token }));
                }
            }
            w
        }
        /// The action on a copy: what it would answer.
        pub fn would(&self, who: &str, a: Action) -> Result<(Model, Outcome), String> {
            self.m.step(self.now, who, &a)
        }
        pub fn act(&mut self, who: &str, a: Action) -> Result<Outcome, String> {
            let (next, out) = self.m.step(self.now, who, &a)?;
            self.m = next;
            Ok(out)
        }
        pub fn ok(&mut self, who: &str, a: Action) -> Outcome {
            self.act(who, a.clone())
                .unwrap_or_else(|t| panic!("{who} {a:?} was refused: {t}"))
        }
        pub fn copy(&self) -> W {
            W {
                m: self.m.clone(),
                now: self.now,
            }
        }
        /// The exit queue of `lend-earn-pool-short`: a whole exit is paid in one clock step.
        pub fn fast_queue(&mut self) {
            let mut par = self.m.s2.markets[&MK].params.clone();
            par.exit_rate_ppm = 1_000_000;
            par.exit_day = 600;
            self.ok(
                "ex",
                Action::Two(Action2::SetParams {
                    market: MK,
                    params: par,
                }),
            );
            assert!(
                ex_model::check2::tied(&self.m),
                "the parameters keep the tie"
            );
        }
        pub fn exit_all(&mut self) {
            let shares = self
                .m
                .ledger
                .balance(&Address::spot("lp"), self.m.markets[&MK].share_token);
            self.ok(
                "lp",
                Action::ExitPool {
                    market: MK,
                    shares,
                    at_least: Pair { base: 0, quote: 0 },
                },
            );
        }
        pub fn poke(&mut self, secs: u32) -> Result<Outcome, String> {
            self.now += secs;
            self.act("tak", poke())
        }
        pub fn pool(&self) -> (u64, u64) {
            (self.m.markets[&MK].x, self.m.markets[&MK].y)
        }
        pub fn position(&self, who: &str) -> Position {
            self.m
                .s2
                .positions
                .get(&(who.to_string(), MK))
                .cloned()
                .unwrap_or_default()
        }
        /// What `who` holds (base, quote), owes (base, quote), and whether inside the line.
        pub fn stands(&self, who: &str) -> ([u64; 2], [u64; 2], bool) {
            let p = self.position(who);
            (
                p.held,
                [self.m.debt(MK, 0, p.ds[0]), self.m.debt(MK, 1, p.ds[1])],
                self.m.inside_position(MK, &p),
            )
        }
        pub fn lost(&self, t: usize) -> u64 {
            self.m.s2.markets[&MK].debt[t].lost
        }
    }

    pub fn poke() -> Action {
        Action::Two(Action2::Poke { market: MK })
    }
    pub fn cover() -> Action {
        Action::Two(Action2::Cover { market: MK, max: 2 })
    }
    pub fn to_margin(token: u32, amount: u64) -> Action {
        Action::ToMargin {
            market: MK,
            token,
            amount,
        }
    }
    pub fn to_spot(token: u32, amount: u64) -> Action {
        Action::ToSpot {
            market: MK,
            token,
            amount,
        }
    }
    pub fn take(mode: u8, side: u8, amount: u64) -> Action {
        let worst_price = if side == BUY {
            Ratio {
                quote: u64::MAX,
                base: 1,
            }
        } else {
            Ratio {
                quote: 1,
                base: u64::MAX,
            }
        };
        Action::Take {
            market: MK,
            mode,
            side,
            amount,
            worst_price,
            at_least: 0,
        }
    }
    pub fn ask(amount: u64, quote: u64, base: u64) -> Action {
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount,
            limit: Ratio { quote, base },
            kind: 0,
        })
    }
    /// A cover leg's figures: (debt, target, raised, sold, fee, penalty, dust, loss).
    pub fn leg(c: &CoverLeg) -> (u64, u64, u64, u64, u64, u64, u64, u64) {
        (
            c.debt, c.target, c.raised, c.sold, c.fee, c.penalty, c.dust, c.loss,
        )
    }
    const RICH: u64 = 1 << 50;
    pub const PEOPLE: [(&str, u64, u64); 5] = [
        ("lp", RICH, RICH),
        ("ann", RICH, RICH),
        ("mal", RICH, RICH),
        ("tak", RICH, RICH),
        ("dave", RICH, RICH),
    ];

    /// THE RULES BEFORE RULING C OF 19 DEC, planted together: the slice not asked I16, the
    /// floor read by neither the line nor the debt limit, K1c only after interest. A clock
    /// step run under them makes the states the play found; since the ruling no action does.
    pub fn before_ruling_c() -> Faults {
        Faults::one(Fault::SliceUnaskedI16)
            .with(Fault::LineFloorUnread)
            .with(Fault::DebtLimitOfReserve)
            .with(Fault::ClockK1ChargedOnly)
    }

    /// A SHORT AT THE MARGIN LIMIT BESIDE A POOL AT ITS BASE FLOOR. Base precision 6 (the pool's
    /// base floor is one whole token, 1,000,000 atoms), quote precision 4; pool 5,000,000
    /// base and 500,000,000 quote, fee 1000. Ann brings 3,000,000 quote and sells 100,000
    /// base on margin: the band ends the sale at 63,696 sold, 63,760 borrowed. She takes
    /// out all the margin limit allows, 2,374,817 quote (one atom more is refused `over the
    /// margin limit`), and holds 6,914,660. `before_exit` runs then (a third party's order). The provider leaves with
    /// all 5,000,000 shares. `fast`: the queue pays a whole exit in one clock step, and one
    /// poke 600 s later leaves x 1,000,000 (the floor), y 97,500,028.
    /// THAT STATE IS NO LONGER REACHED BY ACTIONS (ruling C: a slice is cut where I16 still
    /// holds and the debt limit reads the reserve above its floor): the ONE clock step that
    /// makes it is run under the rules before the ruling (`before_ruling_c`, planted for that
    /// step alone); everything after it runs the rules as built.
    pub fn short_at_the_line(fast: bool, before_exit: impl FnOnce(&mut W)) -> W {
        let mut w = W::new(6, 4, 5_000_000, 500_000_000, 1000, &PEOPLE);
        if fast {
            w.fast_queue();
        }
        w.ok("ann", to_margin(QUOTE, 3_000_000));
        let out = w.ok("ann", take(1, SELL, 100_000));
        let more = out.more.take.expect("a margin take");
        assert_eq!((more.borrowed, more.stopped), (63_760, 3));
        assert_eq!(
            w.would("ann", to_spot(QUOTE, 2_374_818)).map(|_| ()),
            Err("over the margin limit".to_string())
        );
        w.ok("ann", to_spot(QUOTE, 2_374_817));
        assert_eq!(w.stands("ann"), ([0, 6_914_660], [63_760, 0], true));
        before_exit(&mut w);
        w.exit_all();
        if fast {
            w.m.faults = before_ruling_c();
            w.poke(600).expect("the clock step");
            w.m.faults = Faults::NONE;
            assert_eq!(w.pool(), (1_000_000, 97_500_028));
            assert_eq!(w.stands("ann"), ([0, 6_914_660], [63_760, 0], false));
        }
        w
    }
}

/// RULINGS A AND B OF 19 DEC, THE PROPERTY IN ITS STRONGEST FORM: AN ORDER OF A THIRD PARTY
/// AT A PRICE WORSE THAN THE POOL'S NEVER CHANGES A COVER STEP. One clock step (the fast
/// queue; the tie holds): the pool stands at its base floor and sells no base; ann, 63,760
/// base owed against 6,914,660 quote, is outside her line. `cover` makes two steps that sell
/// nothing, WHATEVER RESTS ON THE BOOK above the pool's price (97.5): an ask at the grid's
/// top, at 10,000,000, at 600,064 (eleven atoms of which she could pay) or at 105.
/// THE ALARM: such a step is not a quiet wait. A cover was due and nothing could be sold
/// because the pool can sell none of the token: the step check fails it by name (since
/// ruling C no action reaches this state: `short_at_the_line` makes it under the rules before).
/// PLANTED, each red here:
///   CoverPaysAnyLevel (the pool's own reach taken out): the ask at 600,064 is PAID for 11
///     atoms, 11 * 600,064 = 6,600,704 with fee 6,601 and penalty 6,600 (nothing booked: the
///     level she can pay no more of is no level), and the ask at 105 is bought;
///   LevelEndsCover (the whole reading before 19 Dec): the ask at the grid's top ends the
///     sale as out of collateral: K6 takes her 6,914,660 quote and books 63,760 base;
///   DryCoverUnsaid: the alarm is not said and the step check passes the empty steps.
#[test]
fn an_order_worse_than_the_pool_never_changes_a_cover() {
    use far::*;
    let base = short_at_the_line(true, |_| {});
    let empty = (63_760, 63_760, 0, 0, 0, 0, 0, 0);
    // What the cover does and leaves: the answer, the legs, the alarm, her position, the
    // pool's reserves, what is lost.
    let covered = |mut w: W| {
        w.now += 1;
        let before = w.m.clone();
        let (after, out) = w.would("tak", cover()).expect("the cover");
        let said = ex_model::check::check_step(&before, "tak", &cover(), &after, &out);
        w.m = after;
        (
            out.result.clone(),
            out.more.covers.iter().map(leg).collect::<Vec<_>>(),
            out.more.dry.clone(),
            out.more.losses.clone(),
            w.stands("ann"),
            w.pool(),
            w.lost(0),
            said,
        )
    };
    let alarm = "K4: ann market 1 token 0: a cover was due and nothing could be sold: the pool can sell none of the token";
    let dry = vec![("ann".to_string(), 1, 0), ("ann".to_string(), 1, 0)];
    let waits = (
        Answer::Number(2),
        vec![empty, empty],
        dry,
        vec![],
        ([0, 6_914_660], [63_760, 0], false),
        (1_000_000, 97_500_028),
        0,
        Err(alarm.to_string()),
    );
    assert_eq!(covered(base.copy()), waits);
    let asks = [
        (3_000, TOP),
        (3_000, 10_000_000),
        (3_000, 600_000),
        (100_000, 105),
    ];
    for (amount, quote) in asks {
        let mut w = base.copy();
        w.ok("mal", ask(amount, quote, 1));
        assert_eq!(covered(w), waits, "an ask of {amount} at {quote}");
    }
    // PLANTED: the pool's own reach taken out.
    let planted = |fault: Fault, amount: u64, quote: u64| {
        let mut w = base.copy();
        w.m.faults = Faults::one(fault);
        w.ok("mal", ask(amount, quote, 1));
        covered(w)
    };
    let paid = planted(Fault::CoverPaysAnyLevel, 3_000, 600_000);
    assert_eq!(
        (paid.0, paid.1, paid.3, paid.4),
        (
            Answer::Number(2),
            vec![
                (63_760, 63_760, 11, 6_600_704, 6_601, 6_600, 0, 0),
                (63_749, 63_749, 0, 0, 0, 0, 0, 0)
            ],
            vec![],
            ([0, 300_755], [63_749, 0], false)
        )
    );
    // (RE-PINNED AGAIN, 19 Dec, the floor out of the average's reading: under the plant the
    // step buys 30,304 at 105, worse than the pool's price: the least that brings her inside
    // `z > 0`. Under reading (alpha), for some hours: all 63,760 for 6,694,800.)
    let bought = planted(Fault::CoverPaysAnyLevel, 100_000, 105);
    assert_eq!(
        (bought.1, bought.4),
        (
            vec![(63_760, 30_304, 30_304, 3_181_920, 3_182, 3_181, 0, 0)],
            ([0, 3_726_377], [33_456, 0], true)
        )
    );
    // With that bound alone taken out, a level of which she can pay nothing is still no level.
    let top = planted(Fault::CoverPaysAnyLevel, 3_000, TOP);
    assert_eq!((top.1, top.3, top.4), (waits.1.clone(), vec![], waits.4));
    // PLANTED: the whole reading before 19 Dec.
    let booked = planted(Fault::LevelEndsCover, 3_000, TOP);
    assert_eq!(
        (booked.1, booked.3, booked.4),
        (
            vec![(63_760, 100, 0, 0, 0, 0, 6_914_660, 63_760)],
            vec![(1, 0, 63_760, 63_747)],
            ([0, 0], [0, 0], true)
        )
    );
    // PLANTED: the alarm not said.
    let mut w = base.copy();
    w.m.faults = Faults::one(Fault::DryCoverUnsaid);
    let quiet = covered(w);
    assert_eq!(
        (quiet.1, quiet.2, quiet.7),
        (waits.1.clone(), vec![], Ok(()))
    );
}

/// THE SAME UNDER THE SERVICE'S RULE (H; `no_booking`, set BY HAND as in the vectors): with
/// the far ask or without it, a take's K1 makes the same two empty steps, says no event 19,
/// and the take trades nothing (K1a). PLANTED (LevelEndsCover, the reading before 19 Dec):
/// the trial sees a loss, no step is made, `cover` is `nothing to cover` and event 19 says a
/// shortfall of her WHOLE debt for a position whose collateral is worth more than it owes.
#[test]
fn under_the_service_rule_a_far_ask_says_no_shortfall() {
    use ex_model::stage2::Event2;
    use far::*;
    let mut base = short_at_the_line(true, |_| {});
    base.m.s2.no_booking = true;
    let shortfall = |out: &ex_model::Outcome| {
        out.more
            .events
            .iter()
            .filter_map(|e| match e {
                Event2::CoverShort { short, .. } => Some(*short),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for far_ask in [false, true] {
        let mut w = base.copy();
        if far_ask {
            w.ok("mal", ask(3_000, TOP, 1));
        }
        w.now += 1;
        assert_eq!(
            w.would("tak", cover()).map(|(_, out)| out.result),
            Ok(Answer::Number(2))
        );
        let out = w.ok("tak", take(0, SELL, 1_000));
        assert_eq!(shortfall(&out), Vec::<u64>::new(), "{far_ask}");
        assert_eq!(out.transfers.len(), 0);
        assert_eq!(out.more.take.map(|t| (t.covers, t.stopped)), Some((2, 2)));
        assert_eq!(w.stands("ann"), ([0, 6_914_660], [63_760, 0], false));
        assert_eq!(w.lost(0), 0);
    }
    let mut w = base.copy();
    w.m.faults = Faults::one(Fault::LevelEndsCover);
    w.ok("mal", ask(3_000, TOP, 1));
    w.now += 1;
    assert_eq!(
        w.would("tak", cover()).map(|_| ()),
        Err("nothing to cover".to_string())
    );
    let out = w.ok("tak", take(0, SELL, 1_000));
    assert_eq!(shortfall(&out), vec![63_760]);
    assert_eq!(out.more.take.map(|t| (t.covers, t.stopped)), Some((0, 2)));
}

/// THE SAME ON THE DEFAULT PARAMETERS, actions only, UNDER RULING C: the short at the margin
/// limit, the provider's exit paid at 5% a day, a poke every hour for 5,200 hours, with and
/// without a third party's ask of 3,000 atoms at the grid's top resting since before the exit.
/// THE TWO RUNS ARE THE SAME AT EVERY STEP: 449 cover steps, every one sells at the pool, no
/// step is dry, nothing is booked, and the checker's I16 (at the average and at the pool as
/// it stands) holds after every poke. The slices stop where the base reserve
/// above its floor is twice what is lent; each cover lets the next slice go on; THE POOL
/// REACHES ITS FLOOR (x 1,000,000) ONLY WHEN NOTHING OF THE TOKEN IS LENT: she then owes
/// nothing and holds 70,276 quote.
/// PLANTED, each red here:
///   DebtLimitOfReserve alone (the limit of the whole reserve): the slices stop only at
///     the slice's own test at the pool as it stands (`z >= floor` there): the pool stands
///     36,870 over its floor beside 36,870 owed.
///   LineFloorUnread with it (THE FLOOR NOT READ at the pool as it stands either): the step
///     check fails by the line's name at poke 4,521 (the pool 189 short of what is lent
///     above its floor) while the queue is paid on, and the pool comes to its floor with
///     35,972 base still owed.
///   `before_ruling_c` (all four: the rules before the ruling): the play's run again: 76
///     cover steps in 4,651 pokes, the pool at its floor with 36,717 owed, and the next
///     poke's two cover steps sell nothing: THE ALARM, by name.
#[test]
fn a_whole_exit_on_the_default_parameters_reaches_the_floor_only_with_nothing_lent() {
    use ex_model::check2::{no_default, no_default_at};
    use far::*;
    let mut without = short_at_the_line(false, |_| {});
    let mut with = short_at_the_line(false, |w| {
        w.ok("mal", ask(3_000, TOP, 1));
    });
    assert!(ex_model::check2::tied(&with.m));
    let mut limit_only = with.copy();
    limit_only.m.faults = Faults::one(Fault::DebtLimitOfReserve);
    let mut floor_unread = with.copy();
    floor_unread.m.faults = Faults::one(Fault::DebtLimitOfReserve).with(Fault::LineFloorUnread);
    let mut before = with.copy();
    before.m.faults = before_ruling_c();
    let (mut steps, mut unread_failed, mut before_steps) = (0, None, 0);
    for step in 0..5_200 {
        let a = without.poke(3_600).expect("a poke");
        let b = with.poke(3_600).expect("a poke");
        assert!(
            a.more.losses.is_empty() && b.more.losses.is_empty(),
            "{step}"
        );
        assert!(a.more.dry.is_empty() && b.more.dry.is_empty(), "{step}");
        assert_eq!(a.more.covers, b.more.covers, "{step}");
        assert!(b.more.covers.iter().all(|c| c.sold > 0), "{step}");
        steps += b.more.covers.len();
        no_default(&with.m).unwrap_or_else(|t| panic!("{step}: {t}"));
        no_default_at(&with.m, true).unwrap_or_else(|t| panic!("{step}: {t}"));
        limit_only.poke(3_600).expect("a poke");
        let was = floor_unread.m.clone();
        floor_unread.now += 3_600;
        let (after, out) = floor_unread.would("tak", poke()).expect("a poke");
        if unread_failed.is_none() {
            unread_failed = ex_model::check::check_step(&was, "tak", &poke(), &after, &out)
                .err()
                .map(|t| (step, t));
        }
        floor_unread.m = after;
        if step < 4_651 {
            let c = before.poke(3_600).expect("a poke");
            assert!(c.more.dry.is_empty(), "{step}");
            before_steps += c.more.covers.len();
        }
    }
    assert_eq!(steps, 449);
    assert_eq!(without.pool(), with.pool());
    assert_eq!(with.pool(), (1_000_000, 108_670_587));
    assert_eq!(without.stands("ann"), with.stands("ann"));
    assert_eq!(with.stands("ann"), ([0, 70_276], [0, 0], true));
    assert_eq!((with.lost(0), with.lost(1)), (0, 0));
    // PLANTED: the limit of the whole reserve.
    // (RE-PINNED 19 Dec, the floor out of the average's reading: one atom closer; under
    // reading (alpha) the average, an atom under the pool, stopped it at 1,036,871.)
    assert_eq!(limit_only.pool(), (1_036_870, 104_358_874));
    assert_eq!(
        limit_only.stands("ann"),
        ([0, 4_220_216], [36_870, 0], true)
    );
    // PLANTED: the floor not read.
    let (at, said) = unread_failed.expect("the step check fails where the floor is not read");
    assert_eq!(at, 4_521);
    assert!(
        said.starts_with("the pool can sell what is lent: market 1 token 0: the pool holds 1036681 with a floor of 1000000, ann owes of it and reaches levels of 0, and to cover every debt of the token the pool lacks 189 above its floor"),
        "{said}"
    );
    assert_eq!(floor_unread.pool(), (1_000_000, 100_830_225));
    assert_eq!(
        floor_unread.stands("ann"),
        ([0, 4_127_186], [35_972, 0], true)
    );
    // PLANTED: the rules before the ruling, the play's run.
    assert_eq!(before_steps, 76);
    assert_eq!(before.pool().0, 1_000_000);
    before.now += 3_600;
    let was = before.m.clone();
    let (after, out) = before.would("tak", poke()).expect("a poke");
    let empty = (36_717, 36_717, 0, 0, 0, 0, 0, 0);
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![empty, empty]
    );
    assert_eq!(
        ex_model::check::check_step(&was, "tak", &poke(), &after, &out),
        Err("K4: ann market 1 token 0: a cover was due and nothing could be sold: the pool can sell none of the token".to_string())
    );
}

/// FINDING B OF THE PLAY, UNDER RULING C: AN EXIT SLICE STOPS WHERE THE WEAKEST CAN STILL BE
/// COVERED, AND THE COVER ITS THINNING MAKES DUE IS MADE IN THE SAME CLOCK STEP (K1c (b)).
/// Pool 5,000,000,000 base and 2,000,000 quote, the fast queue (the parameters keep the tie).
/// Ann brings 6,000 quote and buys 60,000,000 base on margin (18,317 borrowed), then takes
/// out what the margin limit allows: 49,301,601 held. The provider leaves with everything.
///   ONE CLOCK STEP: the slice pays 3,932,507,724 of the 5,000,000,000 shares and stops at
///   y 432,184 (before the ruling: at y 36,634, where a cover booked 5,311). She is outside
///   her line and inside I16; the step's K1 sells 19,177,128 base at the pool for 7,718 of
///   her debt. Nothing is booked.
///   THE NEXT: the slice goes on, her last 10,599 are covered for 28,324,377 base; she keeps
///   1,705,092 base and owes nothing. THE THIRD leaves the pool at its quote floor (2,048),
///   nothing lent.
/// PLANTED, each red here:
///   SliceUnaskedI16 (the slice not asked): the first clock step's cover sells all her base
///     and K6 BOOKS 5,062 quote.
///   ClockK1ChargedOnly (K1c as before): the slice stops at the same place and nobody covers
///     her: she is left outside her line, the queue's rest behind her.
#[test]
fn an_exit_slice_stops_where_the_weakest_can_still_be_covered() {
    use ex_model::check2::{no_default, no_default_at};
    use far::*;
    let mut w = W::new(6, 4, 5_000_000_000, 2_000_000, 1000, &PEOPLE);
    w.fast_queue();
    w.ok("ann", to_margin(QUOTE, 6_000));
    let out = w.ok("ann", take(1, BUY, 60_000_000));
    assert_eq!(
        out.more.take.map(|t| (t.borrowed, t.stopped)),
        Some((18_317, 0))
    );
    assert!(w.would("ann", to_spot(BASE, 10_698_400)).is_err());
    w.ok("ann", to_spot(BASE, 10_698_399));
    assert_eq!(w.stands("ann"), ([49_301_601, 0], [0, 18_317], true));
    w.exit_all();
    let waiting = |w: &W| w.m.s2.exit_figures("lp", MK).map(|x| x.0);
    assert_eq!(waiting(&w), Some(5_000_000_000));
    let mut unasked = w.copy();
    unasked.m.faults = Faults::one(Fault::SliceUnaskedI16);
    let mut charged_only = w.copy();
    charged_only.m.faults = Faults::one(Fault::ClockK1ChargedOnly);
    let holds = |w: &W| no_default(&w.m).and_then(|_| no_default_at(&w.m, true));
    // The first clock step.
    let out = w.poke(600).expect("the clock step");
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![(18_317, 7_718, 7_718, 19_177_128, 19_178, 19_177, 0, 0)]
    );
    assert!(out.more.losses.is_empty() && out.more.dry.is_empty());
    assert_eq!(waiting(&w), Some(1_067_492_276));
    assert_eq!(w.pool(), (1_073_859_497, 424_466));
    assert_eq!(w.stands("ann"), ([30_086_118, 0], [0, 10_599], true));
    assert_eq!(holds(&w), Ok(()));
    // The next.
    let out = w.poke(600).expect("the clock step");
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![(10_599, 10_599, 10_599, 28_324_377, 28_325, 28_324, 0, 0)]
    );
    assert_eq!(w.pool(), (531_295_185, 188_212));
    assert_eq!(w.stands("ann"), ([1_705_092, 0], [0, 0], true));
    assert_eq!(holds(&w), Ok(()));
    // The third: nothing is lent, and the pool goes to its floor.
    let out = w.poke(600).expect("the clock step");
    assert!(out.more.covers.is_empty());
    assert_eq!(w.pool(), (5_778_386, 2_048));
    assert_eq!((w.lost(0), w.lost(1)), (0, 0));
    // PLANTED: the slice not asked.
    let out = unasked.poke(600).expect("the clock step");
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![(18_317, 13_255, 13_255, 49_208_044, 49_209, 44_348, 0, 5_062)]
    );
    assert_eq!(out.more.losses, vec![(1, 1, 5_062, 0)]);
    // PLANTED: K1c only after interest. THE SLICE ALONE: where it stops.
    let out = charged_only.poke(600).expect("the clock step");
    assert!(out.more.covers.is_empty());
    assert_eq!(charged_only.pool(), (1_054_682_369, 432_184));
    assert_eq!(waiting(&charged_only), Some(1_067_492_276));
    assert_eq!(
        charged_only.stands("ann"),
        ([49_301_601, 0], [0, 18_317], false)
    );
    assert_eq!(holds(&charged_only), Ok(()));
}

/// RULING B'S OTHER SIDE AND RULING D, on a level THE POOL'S PRICE HAS REACHED. By actions:
/// the short of `short_at_the_line`; mal asks 100,000 base at 99.5; tak buys 60,000 base up
/// to that price (the pool's leg ends where one more atom would pass 99.5, then 8,852 atoms
/// of the ask); ann takes out to the margin limit; the provider leaves (the fast queue) and
/// one clock step leaves the pool at its base floor, x 1,000,000 and y 99,499,896, its price
/// AT the ask's (that step is run under the rules before ruling C, `far::before_ruling_c`).
///   THE LEVEL IS TAKEN: `cover` buys 24,919 atoms of the ask for ceil(24,919 * 99.5) =
///   2,479,441, fee 2,480, penalty 2,479; she owes 38,841 against 4,430,260 and is inside.
///   D, with ONE THING SET BY HAND, the level's `acc` one under the top of a u128 (the play
///   did not bring one there): a fill would not fit, so the level is NO LEVEL for the cover:
///   the steps sell nothing (the alarm names them: the pool is at its floor) and THE MARKET
///   GOES ON: pokes that charge interest and a bystander's deposit are taken.
///   PLANTED (LevelFigureUnasked, the reading before 19 Dec): `cover` is `overflow`, and from
///   the first clock step that charges interest EVERY action of the market is: the third
///   hourly poke and a bystander's deposit after it.
#[test]
fn a_level_whose_figures_would_not_fit_is_no_level_for_a_cover() {
    use far::*;
    let mut w = W::new(6, 4, 5_000_000, 500_000_000, 1000, &PEOPLE);
    w.fast_queue();
    w.ok("ann", to_margin(QUOTE, 3_000_000));
    w.ok("ann", take(1, SELL, 100_000));
    w.ok("mal", ask(100_000, 199, 2));
    let reach = Action::Take {
        market: MK,
        mode: 0,
        side: BUY,
        amount: 60_000,
        worst_price: Ratio {
            quote: 199,
            base: 2,
        },
        at_least: 0,
    };
    w.ok("tak", reach);
    assert_eq!(w.pool(), (5_012_548, 498_748_342));
    w.ok("ann", to_spot(QUOTE, 2_374_817));
    w.exit_all();
    // (The state is made under the rules before ruling C, as in `short_at_the_line`.)
    w.m.faults = before_ruling_c();
    w.poke(600).expect("the clock step");
    w.m.faults = Faults::NONE;
    assert_eq!(w.pool(), (1_000_000, 99_499_896));
    assert_eq!(w.stands("ann"), ([0, 6_914_660], [63_760, 0], false));
    w.now += 1;
    // The level the pool's price has reached is taken.
    let before = w.m.clone();
    let (after, out) = w.would("tak", cover()).expect("the cover");
    // RE-PINNED AGAIN, 19 Dec (the ruling on the play at the bound: the floor left the
    // average's reading): the step's target is 24,919 again, the least that brings her
    // inside `z > 0`. (Under ruling C's reading (alpha), for some hours: all 63,760, for
    // 6,344,120 quote, fee 6,345, penalty 6,344.)
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![(63_760, 24_919, 24_919, 2_479_441, 2_480, 2_479, 0, 0)]
    );
    ex_model::check::check_step(&before, "tak", &cover(), &after, &out).expect("no alarm");
    // BY HAND.
    for level in w.m.levels.values_mut() {
        for gen in level.gens.values_mut() {
            gen.acc = u128::MAX - 1;
        }
    }
    let mut planted = w.copy();
    planted.m.faults = Faults::one(Fault::LevelFigureUnasked);
    let empty = (63_760, 63_760, 0, 0, 0, 0, 0, 0);
    let out = w.ok("tak", cover());
    assert_eq!(out.result, Answer::Number(2));
    assert_eq!(
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        vec![empty, empty]
    );
    assert_eq!(out.more.dry.len(), 2);
    assert_eq!(w.stands("ann"), ([0, 6_914_660], [63_760, 0], false));
    w.poke(3_600).expect("the market goes on");
    w.poke(3_600).expect("the market goes on");
    let charged = w.poke(3_600).expect("the market goes on");
    assert_eq!(charged.more.covers.len(), 2);
    w.ok("dave", to_margin(QUOTE, 1_000));
    // PLANTED.
    let overflow = Err("overflow".to_string());
    planted.now += 1;
    assert_eq!(planted.would("tak", cover()).map(|_| ()), overflow);
    planted.poke(3_600).expect("no interest charged");
    planted.poke(3_600).expect("no interest charged");
    assert_eq!(planted.poke(3_600).map(|_| ()), overflow);
    assert_eq!(
        planted.would("dave", to_margin(QUOTE, 1_000)).map(|_| ()),
        overflow
    );
}

/// 19 DEC, THE COORDINATOR'S RULING ON THE STREAM'S FINDING, SHAPE (a): NO TRADE LEAVES THE
/// POOL LESS ABOVE ITS FLOOR THAN IS LENT. A take's pool leg that pays out token `t` ends
/// where `R[t] - floor[t] = SD[t]` (9b's second bound, read above the floor), and the take
/// ends there with that bound's stop code (3).
/// The play's short: 63,760 base lent, base floor 1,000,000. BY HAND the pool is made thin at
/// the same price: its base reserve 1,080,000 (16,240 over the floor and what is lent), its
/// quote reserve in proportion. A taker asks for 50,000 base: the pool leg sells 16,240 and
/// ends; the pool stands at 1,063,760 = 1,000,000 + 63,760.
/// (RE-PINNED WITH RULING C: the pool was set to 1,068,760 and the leg sold 5,000. Under
/// reading (alpha) that state leaves ann OUTSIDE her line: the average still stands at the
/// price before her own sale, its reserve of base is about 0.7% under the pool's, and with
/// her debt covered there the pool would be left under its floor; the taker's action then
/// covers her whole debt first and nothing is lent when its leg runs. At 1,080,000 she is
/// inside and the leg meets the bound.)
/// PLANTED (LegReadsWholeReserve, `R[t] >= SD[t]`): the leg goes on past it.
#[test]
fn a_trade_leaves_the_pool_able_to_sell_what_is_lent() {
    use far::*;
    let mut w = W::new(6, 4, 5_000_000, 500_000_000, 1000, &PEOPLE);
    w.ok("ann", to_margin(QUOTE, 3_000_000));
    w.ok("ann", take(1, SELL, 100_000));
    assert_eq!(w.m.s2.markets[&MK].debt[0].sd, 63_760);
    // BY HAND.
    let mk = w.m.markets.get_mut(&MK).expect("market");
    mk.y = (mk.y as u128 * 1_080_000 / mk.x as u128) as u64;
    mk.x = 1_080_000;
    w.now += 1;
    let mut planted = w.copy();
    planted.m.faults = Faults::one(Fault::LegReadsWholeReserve);
    let out = w.ok("tak", take(0, BUY, 50_000));
    println!(
        "the take: pool {:?}, covers {:?}, lent {:?}, ann {:?}",
        w.pool(),
        out.more.covers.iter().map(leg).collect::<Vec<_>>(),
        w.m.s2.markets[&MK].debt[0].sd,
        w.stands("ann")
    );
    assert!(out.more.covers.is_empty());
    assert_eq!(out.more.take.map(|t| t.stopped), Some(3));
    assert_eq!(w.pool().0, 1_063_760);
    assert_eq!(w.m.s2.markets[&MK].debt[0].sd, 63_760);
    let out = planted.ok("tak", take(0, BUY, 50_000));
    println!(
        "planted: pool {:?}, stopped {:?}",
        planted.pool(),
        out.more.take.map(|t| t.stopped)
    );
    assert!(planted.pool().0 < 1_063_760, "{:?}", planted.pool());
}

// ---------------------------------------------------------------------------------------
// RULING C OF 19 DEC, THE STREAMS: A PROVIDER'S WHOLE EXIT BESIDE STANDING DEBT. A seed is the
// whole input. Two markets (the play's): `long` false, the pool whose BASE floor is a fifth of
// it (5,000,000 base, floor 1,000,000) with the play's short at the margin limit and a long
// beside it; `long` true, the pool of 2,000,000 quote with finding B's long at the margin
// limit and a short beside it. `fast`: the queue that pays a whole exit in one clock step
// (exit_rate 1,000,000, exit_day 600); else the default parameters. The provider asks for all
// its shares, in one request or several; a taker moves the price both ways; the borrowers
// borrow more and take collateral out; the clock is poked after a second, a minute, ten
// minutes, an hour, half a day. AFTER EVERY ACCEPTED STEP: the step check (the alarm with
// it), nothing booked, and the checker's full I16, floor-aware, at the average and at the
// pool as it stands.
// THE TWIN (ruling B's property as a stream): a copy of the market in which an outsider rests
// an ask at the grid's top and a bid far under the pool, from before the exit. Every action
// is made in both: the same answer, the same transfers, the same cover steps, and after it
// the same pool, positions and debt.
// ---------------------------------------------------------------------------------------
mod leaving {
    use super::far::*;
    use ex_model::fault::Faults;
    use ex_model::model::{Action, OrderInput};
    use ex_model::stage2::Action2;
    use ex_model::{Address, Pair, Ratio};

    pub struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11
        }
        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    /// What a stream saw.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Seen {
        pub accepted: u32,
        pub refused: u32,
        /// Cover steps, and those that sold something.
        pub covers: u32,
        pub sold: u32,
        /// Clock steps whose slice paid shares, and the shares still waiting at the end.
        pub paid: u32,
        pub waiting: u64,
        /// Steps after which somebody owed base, and quote.
        pub owing: [u32; 2],
    }

    fn bid(amount: u64, quote: u64, base: u64) -> Action {
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: BUY,
            amount,
            limit: Ratio { quote, base },
            kind: 0,
        })
    }

    /// A take with a limit of twice the pool's price (a buy) or half of it (a sale): the
    /// actors' own takes never reach the twin's far orders; only a cover could.
    fn limited(w: &W, mode: u8, side: u8, amount: u64) -> Action {
        let (x, y) = w.pool();
        let worst_price = if side == BUY {
            Ratio {
                quote: y.saturating_mul(2),
                base: x,
            }
        } else {
            Ratio {
                quote: y,
                base: x.saturating_mul(2),
            }
        };
        Action::Take {
            market: MK,
            mode,
            side,
            amount,
            worst_price,
            at_least: 0,
        }
    }

    fn waiting(w: &W) -> u64 {
        w.m.s2
            .exit_figures("lp", MK)
            .map_or(0, |(shares, _)| shares)
    }

    fn state(w: &W) -> String {
        let mk = &w.m.markets[&MK];
        format!(
            "{:?} {:?} {:?}",
            (mk.x, mk.y, mk.fx, mk.fy, mk.t),
            w.m.s2.positions,
            w.m.s2.markets[&MK].debt
        )
    }

    /// The market and its two borrowers, by actions; the twin's far orders with `twin`.
    fn world(long: bool, fast: bool, twin: bool) -> W {
        let mut w = if long {
            W::new(6, 4, 5_000_000_000, 2_000_000, 1000, &PEOPLE)
        } else {
            W::new(6, 4, 5_000_000, 500_000_000, 1000, &PEOPLE)
        };
        if fast {
            w.fast_queue();
        }
        if twin {
            w.ok("mal", ask(3_000, TOP, 1));
            if long {
                w.ok("mal", bid(10_000_000_000, 1, 100_000));
            } else {
                w.ok("mal", bid(1_000_000, 1, 1));
            }
        }
        if long {
            w.ok("ann", to_margin(QUOTE, 6_000));
            w.ok("ann", limited(&w, 1, BUY, 60_000_000));
            w.ok("ann", to_spot(BASE, 10_698_399));
            w.ok("dave", to_margin(QUOTE, 20_000));
            w.ok("dave", limited(&w, 1, SELL, 30_000_000));
        } else {
            w.ok("ann", to_margin(QUOTE, 3_000_000));
            w.ok("ann", limited(&w, 1, SELL, 100_000));
            w.ok("ann", to_spot(QUOTE, 2_374_817));
            w.ok("dave", to_margin(QUOTE, 2_000_000));
            w.ok("dave", limited(&w, 1, BUY, 40_000));
        }
        w
    }

    fn draw(rng: &mut Rng, w: &W, long: bool) -> (&'static str, Action, u32) {
        let (x, _) = w.pool();
        let part = |rng: &mut Rng, most: u64| x / 1_000 * (1 + rng.below(most));
        let shares =
            w.m.ledger
                .balance(&Address::spot("lp"), w.m.markets[&MK].share_token);
        match rng.below(100) {
            0..=34 => {
                let gap = [1, 60, 600, 3_600, 43_200][rng.below(5) as usize];
                ("tak", poke(), gap)
            }
            35..=49 => {
                let side = if rng.below(2) == 0 { BUY } else { SELL };
                ("tak", limited(w, 0, side, part(rng, 30)), 1)
            }
            50..=57 => {
                let side = if long { BUY } else { SELL };
                ("ann", limited(w, 1, side, part(rng, 8)), 1)
            }
            58..=65 => {
                let side = if long { SELL } else { BUY };
                ("dave", limited(w, 1, side, part(rng, 8)), 1)
            }
            66..=73 => {
                let who = if rng.below(2) == 0 { "ann" } else { "dave" };
                let p = w.position(who);
                let t = if p.held[0] > 0 { 0 } else { 1 };
                let amount = p.held[t] / 100 * (1 + rng.below(20));
                (who, to_spot([BASE, QUOTE][t], amount.max(1)), 1)
            }
            74..=79 => ("tak", cover(), 1),
            80..=83 => ("lp", Action::Two(Action2::ClaimExit { market: MK }), 1),
            _ => {
                // The provider leaves: with all it has, or (one time in three) with half.
                let ask = if rng.below(3) == 0 {
                    shares / 2
                } else {
                    shares
                };
                (
                    "lp",
                    Action::ExitPool {
                        market: MK,
                        shares: ask.max(1),
                        at_least: Pair { base: 0, quote: 0 },
                    },
                    1,
                )
            }
        }
    }

    /// One stream. `faults` are planted in both markets after they are made. `strict`: the
    /// step check and I16 are asked of the first market after every accepted step.
    pub fn stream(
        seed: u64,
        long: bool,
        fast: bool,
        steps: u32,
        faults: Faults,
        strict: bool,
    ) -> Result<Seen, String> {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut w, mut twin) = (world(long, fast, false), world(long, fast, true));
        w.m.faults = faults;
        twin.m.faults = faults;
        let mut seen = Seen::default();
        // The provider asks for everything first: the stream is of its exit.
        let mut next = Some({
            let shares =
                w.m.ledger
                    .balance(&Address::spot("lp"), w.m.markets[&MK].share_token);
            (
                "lp",
                Action::ExitPool {
                    market: MK,
                    shares,
                    at_least: Pair { base: 0, quote: 0 },
                },
                1,
            )
        });
        for i in 0..steps {
            let (who, action, gap) = next.take().unwrap_or_else(|| draw(&mut rng, &w, long));
            w.now += gap;
            twin.now = w.now;
            let (now, text) = (w.now, format!("{action:?}"));
            let at = |t: String| {
                format!(
                    "{t} (seed {seed}, long {long}, fast {fast}, step {i} at {now}: {who} {text})"
                )
            };
            let before = w.m.clone();
            let was = waiting(&w);
            let (a, b) = (
                w.would(who, action.clone()),
                twin.would(who, action.clone()),
            );
            match (a, b) {
                (Err(a), Err(b)) => {
                    if a != b {
                        return Err(at(format!(
                            "THE FAR ORDERS CHANGED A REFUSAL: `{a}`, with them `{b}`"
                        )));
                    }
                    seen.refused += 1;
                }
                (Ok((after, out)), Ok((after2, out2))) => {
                    if (&out.result, &out.transfers, &out.more.covers)
                        != (&out2.result, &out2.transfers, &out2.more.covers)
                    {
                        return Err(at(format!(
                            "THE FAR ORDERS CHANGED A STEP: covers {:?}, with them {:?}",
                            out.more.covers.iter().map(leg).collect::<Vec<_>>(),
                            out2.more.covers.iter().map(leg).collect::<Vec<_>>()
                        )));
                    }
                    if strict {
                        // (A failed step says what the step did: its cover steps, and the
                        // pool, what is lent and the interest not charged before and after.)
                        let figures = |m: &ex_model::model::Model| {
                            let (p, d) = (&m.markets[&MK], &m.s2.markets[&MK].debt);
                            ((p.x, p.y), [d[0].sd, d[1].sd])
                        };
                        ex_model::check::check_step(&before, who, &action, &after, &out).map_err(
                            |t| {
                                at(format!(
                                    "{t}; covers {:?}, forgone {:?}, before {:?}, after {:?}",
                                    out.more.covers.iter().map(leg).collect::<Vec<_>>(),
                                    out.more.forgone,
                                    figures(&before),
                                    figures(&after)
                                ))
                            },
                        )?;
                        if let Some(loss) = out.more.losses.first() {
                            return Err(at(format!("a loss was booked: {loss:?}")));
                        }
                    }
                    seen.accepted += 1;
                    seen.covers += out.more.covers.len() as u32;
                    seen.sold += out.more.covers.iter().filter(|c| c.sold > 0).count() as u32;
                    w.m = after;
                    twin.m = after2;
                    if state(&w) != state(&twin) {
                        return Err(at("THE FAR ORDERS CHANGED THE MARKET".to_string()));
                    }
                    if strict {
                        ex_model::check2::no_default(&w.m).map_err(&at)?;
                        ex_model::check2::no_default_at(&w.m, true).map_err(&at)?;
                    }
                    let is = waiting(&w);
                    if matches!(action, Action::Two(Action2::Poke { .. })) && is < was {
                        seen.paid += 1;
                    }
                    let debt = &w.m.s2.markets[&MK].debt;
                    for t in 0..2 {
                        seen.owing[t] += (debt[t].sd > 0) as u32;
                    }
                }
                (a, b) => {
                    return Err(at(format!(
                        "THE FAR ORDERS CHANGED AN ANSWER: {:?}, with them {:?}",
                        a.map(|x| x.1.result),
                        b.map(|x| x.1.result)
                    )));
                }
            }
        }
        seen.waiting = waiting(&w);
        Ok(seen)
    }
}

/// THE FLOOR IS READ AT THE POOL AS IT STANDS, NOT AT THE AVERAGE (19 Dec, the ruling on the
/// play at the bound; ruling C's reading (alpha), `z >= floor[t]` in M3 and I16, stood for
/// some hours and is turned over here). `z = RR[t] + B - SD[t]` is what the pool is left of
/// the token when every debt of it is covered. On the line of the play's market (base floor
/// 1,000,000; 63,760 base lent) with a position as rich as can be: M3 (`inside`) asks
/// `z > 0` and the price, so one atom under the floor is inside; the slice's test at the
/// pool as it stands (`inside_at_pool`) asks the floor: at it inside, one atom under not.
/// And at the play's floor state (made under the rules before ruling C) a position holding
/// 2^40 quote against the 63,760 is INSIDE its line: nothing in its collateral is short.
/// PLANTED (LineFloorAtAverage, reading (alpha)): one atom under the floor is outside, and
/// so is the rich position. PLANTED (LineFloorUnread): the test at the pool as it stands
/// reads no floor.
#[test]
fn the_floor_is_read_at_the_pool_as_it_stands_not_at_the_average() {
    use far::*;
    let w = short_at_the_line(true, |_| {});
    let mut line = w.m.line(MK, 0);
    assert_eq!((line.floor, line.sd), (1_000_000, 63_760));
    line.rr = line.sd + line.floor;
    assert!(line.inside(1 << 60, 1, 0) && line.inside_at_pool(1 << 60, 1, 0));
    line.rr -= 1;
    assert!(
        line.inside(1 << 60, 1, 0),
        "the average's reading: the price alone"
    );
    assert!(
        !line.inside_at_pool(1 << 60, 1, 0),
        "the pool as it stands: the tokens too"
    );
    line.rr = line.sd;
    assert!(!line.inside(1 << 60, 1, 0), "nothing left: no price");
    let mut rich = w.position("ann");
    rich.held[1] = 1 << 40;
    assert!(w.m.inside_position(MK, &rich));
    let mut planted = w.copy();
    planted.m.faults = Faults::one(Fault::LineFloorAtAverage);
    assert!(!planted.m.inside_position(MK, &rich));
    let mut alpha = planted.m.line(MK, 0);
    alpha.rr = alpha.sd + alpha.floor - 1;
    assert!(!alpha.inside(1 << 60, 1, 0));
    planted.m.faults = Faults::one(Fault::LineFloorUnread);
    let mut unread = planted.m.line(MK, 0);
    assert_eq!(unread.floor, 0);
    unread.rr = unread.sd + 1;
    assert!(unread.inside_at_pool(1 << 60, 1, 0));
}

/// RULING C (3), THE DEBT LIMIT'S ONE READING AT C3: "at its limit" reads the reserve above
/// its floor. The play's short (63,760 base lent); BY HAND the pool's base reserve is set to
/// 1,127,520 (what it can sell is 127,520, twice what is lent: AT the limit) and to one atom
/// more (under it); one clock step a day later. At the limit the rate climbs by the most a
/// step allows, 50,000 to 161,238; an atom under it follows the use, down to 14,606.
/// PLANTED (DebtLimitOfReserve): at 1,127,520 the rate falls as if under the limit.
#[test]
fn the_rate_is_at_its_limit_by_what_the_pool_can_sell() {
    use far::*;
    let rate = |x: u64, faults: Faults| {
        let mut w = short_at_the_line(false, |_| {});
        w.m.faults = faults;
        assert_eq!(w.m.s2.markets[&MK].debt[0].rate, 50_000);
        // BY HAND.
        w.m.markets.get_mut(&MK).expect("market").x = x;
        w.poke(86_400).expect("a clock step");
        w.m.s2.markets[&MK].debt[0].rate
    };
    assert_eq!(rate(1_127_520, Faults::NONE), 161_238);
    assert_eq!(rate(1_127_521, Faults::NONE), 14_606);
    let planted = Faults::one(Fault::DebtLimitOfReserve);
    assert_eq!(rate(1_127_520, planted), 14_606);
}

/// RULING C, THE STREAMS (`leaving::stream`): a provider's whole exit beside standing debt, on
/// both of the play's markets, at the default parameters and at the fast queue's, 6 seeds of
/// 400 steps each. After every accepted step: the step check (the alarm with it), nothing
/// booked, the checker's full I16, floor-aware, at the average and at the pool as it stands;
/// and THE TWIN with an outsider's far ask and far bid answers the same, sends the same,
/// covers the same and stands the same (ruling B's property as a stream).
/// What is asked of each kind of stream beside that: cover steps that sold, clock steps
/// whose slice paid, and steps with base owed and with quote owed (not a stream of refusals).
/// PLANTED, each red here:
///   SliceUnaskedI16, the long market at the fast queue: a loss is booked or I16 fails.
///   The twin: the rules before ruling C with LevelEndsCover (a cover takes any level): at
///     the fast queue, on both markets, THE FAR ORDERS CHANGE a step.
#[test]
fn a_whole_exit_beside_standing_debt_in_streams() {
    for long in [false, true] {
        for fast in [false, true] {
            let mut all = leaving::Seen::default();
            for seed in 1..=6u64 {
                let seen = leaving::stream(seed, long, fast, 400, Faults::NONE, true)
                    .unwrap_or_else(|t| panic!("{t}"));
                all.accepted += seen.accepted;
                all.refused += seen.refused;
                all.covers += seen.covers;
                all.sold += seen.sold;
                all.paid += seen.paid;
                all.waiting += seen.waiting;
                all.owing[0] += seen.owing[0];
                all.owing[1] += seen.owing[1];
            }
            println!("A WHOLE EXIT BESIDE STANDING DEBT, long {long}, fast {fast}, seeds 1 to 6 of 400 steps: {all:?}");
            assert!(
                all.sold > 0 && all.paid > 0 && all.owing[0] > 0 && all.owing[1] > 0,
                "long {long}, fast {fast}: {all:?}"
            );
            assert!(all.accepted > 6 * 100, "long {long}, fast {fast}: {all:?}");
        }
    }
    let said = leaving::stream(
        1,
        true,
        true,
        400,
        Faults::one(Fault::SliceUnaskedI16),
        true,
    )
    .unwrap_err();
    assert!(said.contains("I16") || said.contains("loss"), "{said}");
    // THE LINE "THE POOL CAN SELL WHAT IS LENT", one plant for each rule that keeps it in
    // these streams: the trade's bound above the floor (shape (a)); C4b's "the tokens are
    // there at the pool as it stands"; the slice's cut (its debt limit and I16, both off).
    for (seed, plant) in [
        (1, Faults::one(Fault::LegReadsWholeReserve)),
        (2, Faults::one(Fault::InterestPastSellable)),
        (
            1,
            Faults::one(Fault::SliceUnaskedI16)
                .with(Fault::SliceIgnoresDebtLimit)
                .with(Fault::DebtLimitOfReserve),
        ),
    ] {
        let said = leaving::stream(seed, false, true, 400, plant, true).unwrap_err();
        println!("planted, seed {seed}: {said}");
        // The trade's plant is met by the line itself (the play's step 79: the pool lacks
        // 1,950). The other two are met by THE ALARM, which the step check reads first: the
        // slice's takes the pool to its floor beside 58,827 lent and the cover of the same
        // step is dry; the interest's atoms hide in the allowance of the step's own cover,
        // and the next cover, of the whole debt, ends dry by 3 atoms.
        let (line, alarm) = (
            "the pool can sell what is lent",
            "a cover was due and nothing could be sold",
        );
        let expected = if plant.has(Fault::LegReadsWholeReserve) {
            line
        } else if plant.has(Fault::InterestPastSellable) {
            "I7: market 1 token 0: SD went from"
        } else {
            alarm
        };
        assert!(said.contains(expected), "{said}");
    }
    // THE TWIN HAS TEETH: under the rules before 19 Dec (the level that ends a cover, and
    // the slice as it was) the far orders change a step, in the first seed that reaches one.
    // (The short's market, seed 1, step 8: the far ask ends her cover and K6 books. In the
    // long's market none of the six seeds reaches such a step under the plant.)
    let before = far::before_ruling_c().with(Fault::LevelEndsCover);
    let said = leaving::stream(1, false, true, 400, before, false).unwrap_err();
    assert!(said.contains("THE FAR ORDERS CHANGED A STEP"), "{said}");
}

/// 19 DEC, THE RULING ON THE PLAY AT THE BOUND (found by the stage 2 service's builder in the
/// model at 6a8cdcacec): A POOL AT ITS BOUND PUTS NOBODY OUTSIDE. P1: a position is covered
/// only for a reason in ITS OWN collateral at the worst price. P2: whether the pool holds the
/// tokens is asked at the pool as it stands. The floor left the average's reading (M3, K3,
/// M4 (b), C4b's test at the average, I16); it stays in what is read at the pool as it stands.
/// THE PLAY, by actions only (the vector `line-pool-at-bound`; the far play's market, the
/// fast queue): ann brings 3,000,000 quote and sells 10,400 base on margin (owes 10,411,
/// holds 4,037,841 quote, 3.8 times her debt); the provider asks for all its shares; the
/// poke's slice stops at 1,020,822 base; tak buys 20,000 base and the leg ends at
/// 1,010,411 = floor + what is lent (`stopped` 3); pokes an hour later, thirty days later
/// and ten minutes after that: NOBODY IS COVERED and ann is inside her line with all she
/// held. (The interest of base is under an atom at the first two and is carried; the atom
/// that comes due at the third is forgone by C4b's tokens test: the pool could not sell it.)
/// PLANTED (LineFloorAtAverage: M3 asks `z >= floor` at the average, ruling C's reading
/// (alpha) as first built): the average's reserve reads one atom under the pool's, `z` is
/// one atom under the floor, ann is outside whatever she holds, and the poke after the
/// thirty days covers her WHOLE: 1,069,276 quote sold for the 10,411, fee 1,070, penalty
/// 1,069, reward 534 to the poker; the pool stands at exactly its floor.
/// PLANTED (LineFloorUnread: the floor not read where the tokens are asked at the pool as it
/// stands): the third poke charges the atom, 10,412 lent beside 10,411 the pool can sell,
/// and the step check names it (I7, which works C4b's bound again).
#[test]
fn a_pool_at_its_bound_puts_nobody_outside() {
    use far::*;
    // The play; each poke is checked as a step. Answers ann's position and the cover legs
    // of each of the three pokes after the buy, and what the step check said of each.
    type Poked = (
        ([u64; 2], [u64; 2], bool),
        Vec<(u64, u64, u64, u64, u64, u64, u64, u64)>,
        Result<(), String>,
        Vec<(u32, usize, u64)>,
    );
    let play = |faults: Faults| -> (W, Vec<Poked>) {
        let mut w = W::new(6, 4, 5_000_000, 500_000_000, 1000, &PEOPLE);
        w.fast_queue();
        w.m.faults = faults;
        w.ok("ann", to_margin(QUOTE, 3_000_000));
        let more = w
            .ok("ann", take(1, SELL, 10_400))
            .more
            .take
            .expect("a margin take");
        assert_eq!((more.borrowed, more.stopped), (10_411, 0));
        assert_eq!(w.stands("ann"), ([0, 4_037_841], [10_411, 0], true));
        w.exit_all();
        w.poke(600).expect("the slice");
        assert_eq!(w.pool(), (1_020_822, 101_658_850));
        let more = w.ok("tak", take(0, BUY, 20_000)).more.take.expect("a take");
        assert_eq!(more.stopped, 3);
        assert_eq!(w.pool(), (1_010_411, 102_706_316), "floor + what is lent");
        let mut pokes = vec![];
        for secs in [3_600, 30 * 86_400, 600] {
            let before = w.m.clone();
            w.now += secs;
            let (after, out) = w.would("tak", poke()).expect("a poke");
            let said = ex_model::check::check_step(&before, "tak", &poke(), &after, &out);
            w.m = after;
            pokes.push((
                w.stands("ann"),
                out.more.covers.iter().map(leg).collect(),
                said,
                out.more.forgone.clone(),
            ));
        }
        (w, pokes)
    };
    let (w, pokes) = play(Faults::NONE);
    let untouched = (([0, 4_037_841], [10_411, 0], true), vec![], Ok(()));
    for poke in &pokes {
        assert_eq!((poke.0, poke.1.clone(), poke.2.clone()), untouched);
    }
    // The interest: under an atom at the hour's poke and at the thirty days' (carried); the
    // atom that comes due at the poke after is FORGONE: the pool could not sell it.
    let forgone: Vec<_> = pokes.iter().map(|p| p.3.clone()).collect();
    assert_eq!(forgone, vec![vec![], vec![], vec![(MK, 0, 1)]]);
    assert_eq!(w.pool(), (1_010_411, 102_706_316));
    assert_eq!(
        w.m.s2.markets[&MK].debt[0].sd, 10_411,
        "no interest of base was charged"
    );
    assert_eq!(
        w.would("tak", cover()).map(|_| ()),
        Err("nothing to cover".to_string())
    );
    // The average has caught up and reads one atom under the pool's own reserve.
    assert_eq!(
        w.m.s2.reference_reserves(MK, 1_010_411, 102_706_316),
        [1_010_410, 102_706_315]
    );

    let (w, pokes) = play(Faults::one(Fault::LineFloorAtAverage));
    assert_eq!(pokes[0].0, ([0, 4_037_841], [10_411, 0], true));
    assert_eq!(
        pokes[1].0,
        ([0, 4_037_841], [10_411, 0], false),
        "outside, whatever she holds"
    );
    assert_eq!(pokes[2].0, ([0, 2_966_426], [0, 0], true));
    assert_eq!(
        pokes[2].1,
        vec![(10_411, 10_411, 10_411, 1_069_276, 1_070, 1_069, 0, 0)]
    );
    assert_eq!(w.pool().0, 1_000_000, "the pool at exactly its floor");
    assert_eq!(
        4_037_841 - 2_966_426,
        1_069_276 + 1_070 + 1_069,
        "what it cost her"
    );

    let (w, pokes) = play(Faults::one(Fault::LineFloorUnread));
    assert_eq!(
        w.m.s2.markets[&MK].debt[0].sd, 10_412,
        "the interest was charged"
    );
    let said = pokes[2].2.clone().expect_err("the poke that charged it");
    assert!(
        said.starts_with("I7: market 1 token 0: SD went from 10411 to 10412; interest 0"),
        "{said}"
    );
}
