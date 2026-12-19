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

/// 9b's second bound, `R[t] >= SD[t]`: nothing can be lent in this build,
/// so the debt is SET here (a state no action reaches yet; 2c makes it).
/// With 1,000,000 base of the pool's 1,000,000,000 not lent, a buy of
/// 5,000,000 gets 1,000,000 and the result says 3; and so for quote. (The
/// takes are in the block of the state set, so no interest is charged on it.)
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
        (1_000_000, 999_000_000, Some(3))
    );
    // A sell pays out quote: 10,000,000 of it is not lent.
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
        next.markets[&1].y >= 99_990_000_000 && next.markets[&1].y < 99_990_000_000 + 200,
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

/// Rule 20, typed: BORROW (4) needs BAND (2), COVER (8) and QUEUE (32);
/// what this build has is MARGIN | BAND | BORROW | COVER | QUEUE = 47.
#[test]
fn the_parts_this_build_has() {
    let mut m = state("clock-average", 1);
    let open = |bits| Action::Two(ex_model::stage2::Action2::SetOpen { bits });
    assert_eq!(m.s2.built, 47);
    assert_eq!(m.step(2000, "ex", &open(16)).unwrap_err(), "not built");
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
/// OWED, what bob owed).
fn a_loss_on_a_state_set_by_hand(faults: Faults) -> (u64, u64, u64, u64, u64) {
    use ex_model::math::MIN_Y;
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
        mk.y = MIN_Y + 1_000;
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
    (
        next.markets[&1].fy,
        next.markets[&1].y - MIN_Y,
        d.lost,
        d.owed,
        out.more.losses[0].2,
    )
}

#[test]
fn a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost() {
    let (pot, over_floor, lost, owed, loss) = a_loss_on_a_state_set_by_hand(Faults::NONE);
    assert_eq!((pot, over_floor, owed), (0, 0, 700));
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

/// The level's figures as W reads them: counted sizes, and the row of the bid at 99.
fn level_at(name: &str, steps: usize, faults: Faults) -> (Vec<u64>, [u128; 4], (u32, u32)) {
    let m = at(name, steps, faults);
    let counted = m.walk_w(1, 1).iter().map(|level| level.2).collect();
    let row =
        m.s2.lend
            .iter()
            .find(|((key, _), _)| key.2 == ex_model::Price { m: 792, x: -3 }.rank())
            .map(|(_, lg)| ([lg.sl, lg.sn, lg.sn0, lg.due], (lg.base, lg.base0)))
            .unwrap_or_default();
    (counted, row.0, row.1)
}

/// Run 5, the coordinator's 19:40 line, on vector `notice-run-out`: two lend
/// orders of 25,000,000 base at 99 on one level, 2,475,000,000 quote each.
/// The first notice is given at 4,613, ends at 91,013 and is left un-ended.
/// A notice that has run out takes nothing from the next one, and an order
/// under notice earns nothing.
#[test]
fn a_run_out_notice_takes_nothing_from_the_next() {
    const ORDER: u64 = 2_475_000_000;
    assert_eq!(25_000_000u64 * 99, ORDER);
    assert_eq!(4_613 + 86_400 + 3_600, 94_613);
    let none = Faults::NONE;
    // At 94,612 (the poke), 3,599 s past its end, the second order under no
    // notice: the batch is clamped at 0 and the second order counts whole.
    // Planted (no clamp): it loses ceil(2,475,000,000 * 3,599 / 86,400).
    assert_eq!((ORDER * 3_599).div_ceil(86_400), 103_096_355);
    assert_eq!(level_at("notice-run-out", 17, none).0, [ORDER]);
    assert_eq!(
        level_at("notice-run-out", 17, Faults::one(Fault::NoticeNotClamped)).0,
        [ORDER - 103_096_355]
    );
    // At 94,613 the second notice is given. The batch's earliest end,
    // 91,013, has passed: the first order's batch becomes the OLDER batch
    // (run out: it counts 0), the second starts a batch that ends at
    // 94,613 + 86,400, and counts whole. Rows: `[SL, SN, SN0, due]`.
    assert_eq!(94_613 + 86_400, 181_013);
    let o = ORDER as u128;
    let (counted, row, base) = level_at("notice-run-out", 19, none);
    assert_eq!(counted, [ORDER]);
    assert_eq!((row, base), ([2 * o, o, o, 0], (181_013, 91_013)));
    // Planted (no re-base): it joins, and `E - now * SN` is the order times
    // (-3,600 + 86,400): 82,800 of 86,400 of ONE order.
    assert_eq!(ORDER * 82_800 / 86_400, 2_371_875_000);
    let (counted, row, base) = level_at("notice-run-out", 19, Faults::one(Fault::NoRebase));
    assert_eq!(counted, [2_371_875_000], "planted: no re-base");
    assert_eq!((row, base), ([2 * o, 2 * o, 0, 0], (91_013, 0)));
    // Anybody ends the notice that ran out: its shares leave the older
    // batch, the current one is untouched and the count does not move.
    let (counted, row, base) = level_at("notice-run-out", 22, none);
    assert_eq!(counted, [ORDER]);
    assert_eq!((row, base), ([o, o, 0, 0], (181_013, 0)));
    // Planted (the wrong side): the current batch is emptied and the older
    // one keeps the order that left: the level counts nothing.
    let (counted, row, base) = level_at("notice-run-out", 22, Faults::one(Fault::RebaseWrongSide));
    assert_eq!(counted, [0], "planted: the wrong side");
    assert_eq!((row, base), ([o, 0, o, 0], (0, 91_013)));
    // Planted (endNotice keeps the weight): the older batch keeps shares that are gone.
    let (_, row, _) = level_at(
        "notice-run-out",
        22,
        Faults::one(Fault::EndNoticeKeepsWeight),
    );
    assert_eq!(row, [o, o, o, 0]);
    // What the first order earned: the hour before its notice and no more.
    // `A` stood at 79,022,870,319,798 (per 2^64 atoms of size) at its notice.
    assert_eq!((ORDER as u128 * 79_022_870_319_798) >> 64, 10_602);
    let interest =
        |steps: usize, faults: Faults| at("notice-run-out", steps, faults).interest_of(2);
    assert_eq!(interest(15, none), 10_602);
    assert_eq!(interest(21, none), 10_602, "a day under notice later");
    assert_eq!(
        interest(15, Faults::one(Fault::NoticeNotSettled)),
        0,
        "planted: not fixed at giveNotice"
    );
    assert!(
        interest(21, Faults::one(Fault::NoticedEarns)) > 10_602,
        "planted: it went on earning"
    );
}

/// The level's two batches of notices on vector `notice-rebase` (the
/// coordinator's 20:00 line): five lend orders of 10,000,000 base at 99,
/// 990,000,000 quote each; notices A (order 2) at 1,016, B at 61,496, C at
/// 78,776, D at 104,696, E at 191,096. Rows: `[SL, SN, SN0, due]`, then
/// `(base, base0)`. Nothing is dropped, and a third batch is never needed.
#[test]
fn a_levels_notices_stand_in_two_batches() {
    const ORDER: u64 = 990_000_000;
    const T: u64 = 86_400;
    assert_eq!(10_000_000u64 * 99, ORDER);
    // The ends of A, B, C, D.
    assert_eq!(
        (1_016 + T, 61_496 + T, 78_776 + T, 104_696 + T),
        (87_416, 147_896, 165_176, 191_096)
    );
    let (none, o) = (Faults::NONE, ORDER as u128);
    let one = Faults::one;
    let counted = |steps: usize, faults: Faults| level_at("notice-rebase", steps, faults).0;
    // After C's notice (78,776): two orders gave none; A has 8,640 s left,
    // B 69,120, C all: one batch, 1.9 orders.
    assert_eq!((87_416 - 78_776, 147_896 - 78_776), (8_640, 69_120));
    assert_eq!(ORDER * (8_640 + 69_120 + T) / T, 1_881_000_000);
    assert_eq!(counted(26, none), [2 * ORDER + 1_881_000_000]);
    // Planted (a new batch at every giveNotice): at C's the older batch, A
    // alone, is folded out with a tenth of its notice left.
    assert_eq!(ORDER * 69_120 / T, 792_000_000);
    assert_eq!(
        counted(26, one(Fault::RebaseEarly)),
        [3 * ORDER + 792_000_000]
    );
    // D's notice (104,696): A is 17,280 s over, B has 43,200 s left, C
    // 60,480: the batch counts exactly one order, before the notice and,
    // as the OLDER batch, after it; D counts whole beside it.
    assert_eq!(-17_280 + 43_200 + 60_480, T as i64);
    assert_eq!(counted(30, none), [3 * ORDER]);
    let (now, row, base) = level_at("notice-rebase", 31, none);
    assert_eq!(now, [3 * ORDER]);
    assert_eq!((row, base), ([5 * o, o, 3 * o, 0], (191_096, 87_416)));
    // Planted (one batch only): the old batch goes straight to `due`.
    let (now, row, base) = level_at("notice-rebase", 31, one(Fault::OldBatchDropped));
    assert_eq!(now, [2 * ORDER], "planted: the old batch dropped");
    assert_eq!((row, base), ([5 * o, o, 0, 3 * o], (191_096, 0)));
    // A quarter of a period on (126,296): the older batch counts
    // (-38,880 + 21,600 + 38,880) / 86,400 of an order, D three quarters.
    assert_eq!(
        ORDER * (-38_880i64 + 21_600 + 38_880) as u64 / T,
        247_500_000
    );
    assert_eq!(ORDER * (191_096 - 126_296) / T, 742_500_000);
    assert_eq!(counted(37, none), [2 * ORDER]);
    assert_eq!(
        counted(37, one(Fault::OlderNotCounted)),
        [ORDER + 742_500_000]
    );
    // At 147,896 the older batch is under 0 (-60,480 + 0 + 17,280) and D
    // counts half an order, as if it stood alone.
    assert_eq!(counted(40, none), [ORDER + ORDER / 2]);
    // Planted (no new batch; a new batch only when the formula counts 0): D
    // joined: -60,480 + 0 + 17,280 + 43,200 = 0 seconds of an order at
    // 147,896. (Bob's two steps of that block are refused under the fault,
    // so the model's clock stands at the poke, 147,895: 4 seconds of an order.)
    assert_eq!(ORDER * 4 / T, 45_833);
    assert_eq!(counted(40, one(Fault::NoRebase)), [ORDER + 45_833]);
    assert_eq!(counted(40, one(Fault::RebaseWhenAllOut)), [ORDER + 45_833]);
    // Anybody ends A's notice: it leaves the OLDER batch, which counts C's
    // 17,280 s again.
    assert_eq!(ORDER * 17_280 / T, 198_000_000);
    let (now, row, base) = level_at("notice-rebase", 41, none);
    assert_eq!(now, [ORDER + ORDER / 2 + 198_000_000]);
    assert_eq!((row, base), ([4 * o, o, 2 * o, 0], (191_096, 87_416)));
    // Planted (the wrong side): D's batch is emptied instead.
    let (now, row, base) = level_at("notice-rebase", 41, one(Fault::RebaseWrongSide));
    assert_eq!(now, [ORDER], "planted: the wrong side");
    assert_eq!((row, base), ([4 * o, 0, 3 * o, 0], (0, 87_416)));
    // Planted (endNotice keeps the weight): the older batch keeps A's shares.
    assert_eq!(counted(41, one(Fault::EndNoticeKeepsWeight)), [ORDER / 2]);
    // E's notice at 191,096, D's end: a third batch starts. B and C, run
    // out since 147,896 and 165,176, are folded into `due`; D's batch is
    // the older one and counts 0; E counts whole.
    let (now, row, base) = level_at("notice-rebase", 47, none);
    assert_eq!(now, [ORDER]);
    assert_eq!(
        (row, base),
        ([4 * o, o, o, 2 * o], (191_096 + T as u32, 191_096))
    );
    // Planted (the older batch overwritten): B and C count as orders that gave no notice.
    assert_eq!(counted(47, one(Fault::FoldNever)), [3 * ORDER]);
    // B is cancelled: it leaves `due`.
    let (now, row, _) = level_at("notice-rebase", 49, none);
    assert_eq!((now, row), (vec![ORDER], [3 * o, o, o, o]));
}

/// What random notice schedules on one level showed: the most batches a run
/// made, how often a new batch started while two earlier ones still had
/// members (the fold into `due` with shares in it), the most the level was
/// under the exact count (quote atoms), and the longest a batch counted
/// nothing before its last notice ended (seconds).
#[derive(Debug, Default)]
struct Schedules {
    batches: usize,
    folds: u32,
    under: u128,
    early: u32,
    notices: u32,
}

/// Random schedules of `giveNotice`, `endNotice`, `cancel` and new lend
/// orders on the bid at 99 of `notice-rebase` (dave's orders, bob standing
/// on the level). THE REFERENCE is kept here, apart from the engine, with
/// as many batches as the schedule makes and no fold: a notice joins the
/// latest batch while that batch's first end has not passed and a member of
/// it is still noticed, else it starts a batch; a batch counts
/// `clamp(floor(sum of sl * (ends - now) / notice_secs), 0, its shares)`.
/// After every step the level's count is the reference's, to the atom: so
/// the engine's two batches and `due` are enough, and a third is never needed.
fn notice_schedules(faults: Faults, seeds: std::ops::Range<u64>) -> Schedules {
    use serde_json::json;
    const T: u128 = 86_400;
    let rank = ex_model::Price { m: 792, x: -3 }.rank();
    let order = |n: u64| json!({ "order": n.to_string() });
    let amount = |n: u64| json!({ "market": 1, "token": 1, "amount": n.to_string() });
    let start = at("notice-rebase", 16, faults);
    let g0 = *start
        .s2
        .lend
        .iter()
        .find(|((key, _), lg)| key.2 == rank && lg.sl > 0)
        .map(|((_, g), _)| g)
        .expect("the level");
    let mut seen = Schedules::default();
    for seed in seeds {
        let mut x = seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut rnd = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let mut m = start.clone();
        let mut now = 1_016u32;
        let mut batches: Vec<(u32, Vec<u64>)> = vec![];
        let noticed = |m: &Model, id: &u64| {
            m.s2.lend_orders
                .get(id)
                .filter(|lo| lo.sl > 0 && lo.notice_ends != 0)
                .cloned()
        };
        for step in 0..50 {
            now +=
                [600u32, 3_600, 14_400, 30_000, 50_000, 90_000][rnd(6) as usize] + rnd(500) as u32;
            let go = |m: &mut Model, who: &str, name: &str, args: serde_json::Value| {
                let act = vector::action(name, &args).unwrap();
                match m.step(now, who, &act) {
                    Ok((next, _)) => {
                        *m = next;
                        true
                    }
                    Err(_) => false,
                }
            };
            go(&mut m, "carol", "poke", json!({ "market": 1 }));
            let ids = |m: &Model, with_notice: bool| -> Vec<u64> {
                m.s2.lend_orders
                    .iter()
                    .filter(|(_, lo)| {
                        lo.sl > 0 && lo.g == g0 && (lo.notice_ends != 0) == with_notice
                    })
                    .map(|(id, _)| *id)
                    .collect()
            };
            match rnd(8) {
                0..=3 => {
                    let free = ids(&m, false);
                    if !free.is_empty() {
                        let id = free[rnd(free.len() as u64) as usize];
                        // Bob to 1,000 atoms inside his line, so the order is needed.
                        let takes = |m: &Model, n: u64| {
                            m.step(now, "bob", &vector::action("toSpot", &amount(n)).unwrap())
                        };
                        if takes(&m, 1_001).is_ok() {
                            let (mut lo, mut hi) = (1_001u64, 600_000_000u64);
                            while hi - lo > 1 {
                                let mid = lo + (hi - lo) / 2;
                                if takes(&m, mid).is_ok() {
                                    lo = mid;
                                } else {
                                    hi = mid;
                                }
                            }
                            m = takes(&m, lo - 1_000).expect("to the line").0;
                        }
                        if go(&mut m, "dave", "giveNotice", order(id)) {
                            seen.notices += 1;
                            let live = |members: &Vec<u64>| {
                                members
                                    .iter()
                                    .filter(|o| **o != id && noticed(&m, o).is_some())
                                    .count()
                            };
                            match batches.last_mut() {
                                Some((first, members)) if now < *first && live(members) > 0 => {
                                    members.push(id)
                                }
                                _ => {
                                    if batches.iter().filter(|(_, b)| live(b) > 0).count() >= 2 {
                                        seen.folds += 1;
                                    }
                                    batches.push((now + T as u32, vec![id]));
                                }
                            }
                        }
                        go(&mut m, "bob", "toMargin", amount(3_000_000));
                    }
                }
                4 => {
                    let all = ids(&m, true);
                    if !all.is_empty() {
                        go(
                            &mut m,
                            "alice",
                            "endNotice",
                            order(all[rnd(all.len() as u64) as usize]),
                        );
                    }
                }
                5 => {
                    let all: Vec<u64> = ids(&m, true).into_iter().chain(ids(&m, false)).collect();
                    if !all.is_empty() {
                        go(
                            &mut m,
                            "dave",
                            "cancel",
                            order(all[rnd(all.len() as u64) as usize]),
                        );
                    }
                }
                6 => {
                    go(
                        &mut m,
                        "dave",
                        "placeLimit",
                        json!({ "order": { "market": 1, "mode": 0, "side": 0, "amount": "10000000", "limit": { "quote": "792", "base": "8" }, "kind": 2 } }),
                    );
                }
                _ => {}
            }
            // The level as the engine counts it, against the reference and the exact count.
            let Some((key, _)) =
                m.s2.lend
                    .iter()
                    .find(|((key, g), lg)| key.2 == rank && *g == g0 && lg.sl > 0)
                    .map(|(k, lg)| (*k, lg.clone()))
            else {
                break;
            };
            let Some(gen) = m.levels[&key.0]
                .gens
                .get(&g0)
                .filter(|gen| gen.open && gen.s > 0)
            else {
                break;
            };
            let t = m.s2.markets[&1].time as u128;
            let free: u128 = ids(&m, false)
                .iter()
                .map(|id| m.s2.lend_orders[id].sl)
                .sum();
            let (mut counted, mut exact) = (free, free * T);
            for (_, members) in &batches {
                let (mut sn, mut e, mut last) = (0u128, 0u128, 0u32);
                for lo in members.iter().filter_map(|id| noticed(&m, id)) {
                    sn += lo.sl;
                    e += lo.sl * lo.notice_ends as u128;
                    exact += lo.sl * (lo.notice_ends as u128).saturating_sub(t);
                    last = last.max(lo.notice_ends);
                }
                let left = if e > t * sn {
                    ((e - t * sn) / T).min(sn)
                } else {
                    0
                };
                counted += left;
                if left == 0 && last as u128 > t {
                    seen.early = seen.early.max(last - t as u32);
                }
            }
            let size = |shares: u128| shares * gen.r as u128 / gen.s;
            let got: u128 = m
                .walk_w(1, 1)
                .iter()
                .filter(|l| l.0 == key.0)
                .map(|l| l.2 as u128)
                .sum();
            assert_eq!(
                got,
                size(counted),
                "seed {seed}, step {step}, time {t}: the level's count against the reference with {} batches",
                batches.len()
            );
            let exact = size(exact / T);
            assert!(
                got <= exact,
                "seed {seed}, step {step}: the level counts {got}, its orders commit {exact}"
            );
            seen.under = seen.under.max(exact - got);
            seen.batches = seen.batches.max(batches.len());
        }
    }
    seen
}

/// The coordinator's 20:00 line: two batches side by side are enough.
#[test]
fn a_third_batch_of_notices_is_never_needed() {
    let seen = notice_schedules(Faults::NONE, 0..150);
    println!("notice-schedules: 150 schedules of 50 steps: {seen:?}");
    // The schedules made what the sentence is about: runs of many batches,
    // and new batches starting while two earlier ones still had members.
    assert!(
        seen.batches >= 5 && seen.folds >= 20 && seen.notices >= 500,
        "{seen:?}"
    );
    // The error that remains is of notices that ran at the same time: a
    // batch counts nothing at most one period before its last notice ends.
    assert!(seen.early < 86_400 && seen.early > 0, "{seen:?}");
    // Each planted rule breaks the equality with the reference (or counts
    // more than the orders commit).
    for fault in [
        Fault::OldBatchDropped,
        Fault::FoldNever,
        Fault::OlderNotCounted,
        Fault::NoRebase,
        Fault::RebaseWhenAllOut,
        Fault::RebaseEarly,
        Fault::RebaseWrongSide,
    ] {
        assert!(
            std::panic::catch_unwind(|| notice_schedules(Faults::one(fault), 0..150)).is_err(),
            "{fault:?}: the schedules held with the fault planted"
        );
    }
}

/// `notice_secs` lowered while notices run (the order row does not keep when
/// its notice began, so the side rule can take an order of the older batch
/// for one of the current): what its own side cannot give is taken from the
/// others, and the level's `SN + SN0 + due` stays the noticed shares of its orders.
#[test]
fn a_lowered_notice_period_leaves_no_shares_behind() {
    const ORDER: u128 = 990_000_000;
    let play = |faults: Faults| {
        // `notice-rebase` after the poke at 61,495: A (order 2) runs to 87,416.
        let mut m = at("notice-rebase", 19, faults);
        let step = |m: &mut Model, time: u32, who: &str, name: &str, args: serde_json::Value| {
            let act = vector::action(name, &args).unwrap();
            *m = m
                .step(time, who, &act)
                .unwrap_or_else(|t| panic!("{name} {args}: {t}"))
                .0;
        };
        let order = |n: u64| serde_json::json!({ "order": n.to_string() });
        // Dave lends twice an order's size more on the level: order 7.
        step(
            &mut m,
            61_496,
            "dave",
            "placeLimit",
            serde_json::json!({ "order": { "market": 1, "mode": 0, "side": 0, "amount": "20000000", "limit": { "quote": "792", "base": "8" }, "kind": 2 } }),
        );
        assert_eq!(m.s2.lend_orders[&7].sl, 2 * ORDER);
        // Bob to his line, so every order of the level is needed (the most
        // he may take back, found by asking the model; no figure of the test).
        let takes = |m: &Model, n: u64| {
            let args = serde_json::json!({ "market": 1, "token": 1, "amount": n.to_string() });
            m.step(61_496, "bob", &vector::action("toSpot", &args).unwrap())
        };
        let (mut lo, mut hi) = (1u64, 60_000_000u64);
        assert!(takes(&m, lo).is_ok() && takes(&m, hi).is_err());
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if takes(&m, mid).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        m = takes(&m, lo).expect("to the line").0;
        // Order 7 joins A's batch: it ends at 61,496 + 86,400 = 147,896.
        step(&mut m, 61_496, "dave", "giveNotice", order(7));
        // The period is lowered to an hour.
        let mut p = m.s2.markets[&1].params;
        p.notice_secs = 3_600;
        m = m
            .step(
                61_497,
                "ex",
                &Action::Two(ex_model::stage2::Action2::SetParams {
                    market: 1,
                    params: p,
                }),
            )
            .expect("setParams")
            .0;
        // At 104,696 A has run out: order 3's notice starts a new batch. It
        // ends at 108,296, BEFORE order 7's notice, which is in the older batch.
        step(&mut m, 104_696, "dave", "giveNotice", order(3));
        let row = |m: &Model| {
            let lg = m.s2.lend.values().find(|lg| lg.sl > 0).expect("the level");
            ([lg.sl, lg.sn, lg.sn0, lg.due], (lg.base, lg.base0))
        };
        assert_eq!(
            row(&m),
            ([7 * ORDER, ORDER, 3 * ORDER, 0], (108_296, 87_416))
        );
        // At 147,896 anybody ends the three notices: 7 (taken for one of the
        // current batch: it gives 1 order's shares, the older batch the other), 3, 2.
        step(&mut m, 147_896, "alice", "endNotice", order(7));
        let after_7 = row(&m);
        step(&mut m, 147_896, "alice", "endNotice", order(3));
        step(&mut m, 147_896, "alice", "endNotice", order(2));
        (after_7, row(&m), m.walk_w(1, 1)[0].2)
    };
    let (after_7, end, counted) = play(Faults::NONE);
    assert_eq!(after_7, ([5 * ORDER, 0, 2 * ORDER, 0], (0, 87_416)));
    assert_eq!(end, ([3 * ORDER, 0, 0, 0], (0, 0)));
    assert_eq!(
        counted,
        3 * ORDER as u64,
        "the three orders that gave no notice"
    );
    // Planted (its own side only): the older batch keeps an order's shares
    // that are gone, for good: an order that gave no notice is not free.
    let (after_7, end, _) = play(Faults::one(Fault::NoticeSpillOff));
    assert_eq!(after_7, ([5 * ORDER, 0, 3 * ORDER, 0], (0, 87_416)));
    assert_eq!(end, ([3 * ORDER, 0, ORDER, 0], (0, 87_416)));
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
    let mut held = at("notice-run-out", 0, Faults::NONE);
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
/// does not thin, `NoticeNotThinned` in `notice-thins`; see below what G made of it.)
#[test]
fn the_vector_runner_holds_no_default() {
    let v = file("lend-earn-pool-short");
    assert!(vector::write(&v, Faults::NONE).is_ok());
    match vector::write(&v, Faults::one(Fault::SliceIgnoresDebtLimit)) {
        Err(vector::Trouble::Invariant(10, t)) => assert!(
            t.starts_with("I16, no default: K6 booked a loss of 27110818 of token 1 of market 1"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
    let v = file("notice-thins");
    assert!(vector::write(&v, Faults::NONE).is_ok());
    // A notice that does not thin (`NoticeNotThinned`) was this test's second red until G of
    // 22:30 (rule 21: every action has a cover step): with no cover step on the market
    // nobody covered bob at the notice's end and "no default" named step 26. With one step
    // the clock step of his own `endNotice` covers him, and the fault is caught by the
    // vector's own steps alone (the collateral he may take back at half the commitment).
    assert!(vector::write(&v, Faults::one(Fault::NoticeNotThinned)).is_ok());
    assert!(vector::check(&v, Faults::one(Fault::NoticeNotThinned)).is_err());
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
    assert!(vector::write(&v, Faults::one(Fault::SliceIgnoresDebtLimit)).is_err());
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
    assert_eq!(
        figures(8, Faults::NONE),
        (50_108_702_776, 500_774_142, 499_774_142, 501_087_027)
    );
    assert_eq!(
        figures(11, Faults::NONE),
        (20_108_722_168, 200_961_660, 199_961_660, 201_087_221)
    );
    // Bob has paid everything back: the last slice retires what waited.
    assert_eq!(figures(13, Faults::NONE).2, 0);
    // PLANTED (SliceIgnoresDebtLimit): the rule before, down to what is lent: 994,992,258
    // shares go at once, the quote reserve stands at 501,087,086 beside 501,087,027 lent, and
    // the cover that follows in the same step cannot pay it: K6 books 125,546,338.
    match vector::write(
        &file("exit-queue-debt-limit"),
        Faults::one(Fault::SliceIgnoresDebtLimit),
    ) {
        Err(vector::Trouble::Invariant(7, t)) => assert!(
            t.starts_with("I16, no default: K6 booked a loss of 125546338 of token 1 of market 1"),
            "{t}"
        ),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// 7L's `pool is lent out` (a lender's interest is paid out of the POOL row, and the row
/// can be short of it). Under the rules of run 5's 22:30 decisions no vector reaches it: a
/// slice keeps what is lent within the debt limit (C) and interest is not charged past what
/// the weakest can pay (B). With the three rules planted off (the slice down to what is
/// lent, the interest in full, no cover after it) `lend-earn-pool-short` is the case it was:
/// thirty days of interest are owed to dave's order and the row holds little more than the
/// pot. (Planted, `InterestPoolUnchecked`: not asked, and the transfer fails in Tokens.)
#[test]
fn the_pool_row_short_of_interest() {
    let before = Faults::one(Fault::SliceIgnoresDebtLimit)
        .with(Fault::InterestBoundOff)
        .with(Fault::ClockNoCover);
    let v = file("lend-earn-pool-short");
    let step = &v["steps"][11];
    assert_eq!(
        (step["sender"].as_str(), step["action"].as_str()),
        (Some("dave"), Some("claim"))
    );
    let claim = vector::action("claim", &step["args"]).unwrap();
    let time = step["time"].as_u64().unwrap() as u32;
    // Under the rules the claim is paid (the vector).
    assert!(step["expect"]["refused"].is_null());
    let short = at("lend-earn-pool-short", 11, before);
    assert_eq!(
        short.step(time, "dave", &claim).unwrap_err(),
        "pool is lent out"
    );
    let mut unasked = short.clone();
    unasked.faults = before.with(Fault::InterestPoolUnchecked);
    let told = unasked.step(time, "dave", &claim).map(|_| ());
    println!("not asked: {told:?}");
    assert!(told.is_err() && told != Err("pool is lent out".to_string()));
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
/// covers bob (798,867 base sold for 79,131,060 quote, reward 399 to her); two are still
/// outside: ACCEPTED, nothing moved, event 18. Step 25, her `cancel` of lend order 2: the
/// action's own step covers carol (724,243 for 71,700,057); dave is outside: the order stays,
/// event 18. Step 26, `toSpot` again: dave is covered (649,799 for 64,330,101), nobody is
/// outside, 1,000,000 move. Step 27: the order leaves.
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
        (1, "bob", 798_867, 79_131_060, 399)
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
    // Step 25: the lend order's `cancel`: carol covered, dave outside, the order stays.
    let (m, o) = play(25, Faults::NONE).expect("accepted");
    let c = &o.more.covers[0];
    assert_eq!(
        (o.more.covers.len(), c.account.as_str(), c.sold, c.raised),
        (1, "carol", 724_243, 71_700_057)
    );
    assert_eq!(outside(&m), 1);
    assert!(m.orders.contains_key(&2) && m.s2.lend_orders.contains_key(&2));
    assert_eq!(waits(&o), [("alice".to_string(), 1, 3, 0, 0, 2)]);
    assert_eq!(
        play(25, Faults::one(Fault::TakeOutRefused)).unwrap_err(),
        "covers come first"
    );
    let (past, _) = play(25, Faults::one(Fault::TakeOutPastBacklog)).expect("accepted");
    assert!(!past.orders.contains_key(&2));
    // `cancelAll` in its place: her ordinary order leaves, the lend order stays, event 18.
    let all = vector::action("cancelAll", &serde_json::json!({ "market": 1 })).unwrap();
    let time = v["steps"][25]["time"].as_u64().unwrap() as u32;
    let (m, o) = at(name, 25, Faults::NONE)
        .step(time, "alice", &all)
        .expect("accepted");
    assert!(!m.orders.contains_key(&1) && m.orders.contains_key(&2));
    assert_eq!(waits(&o), [("alice".to_string(), 1, 4, 0, 0, 2)]);
    // Step 26: pressed again: dave covered, nobody outside, the 1,000,000 move.
    let (m, o) = play(26, Faults::NONE).expect("accepted");
    assert_eq!(
        (o.more.covers[0].account.as_str(), o.more.covers[0].sold),
        ("dave", 649_799)
    );
    assert_eq!((outside(&m), row(&m)), (0, 2_000_000));
    assert!(waits(&o).is_empty());
    // Step 27: the order leaves.
    let (m, o) = play(27, Faults::NONE).expect("accepted");
    assert!(!m.orders.contains_key(&2) && waits(&o).is_empty());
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
