//! Stage 2 (2b, 2f): figures worked out by hand against what the MODEL
//! answers now. Every number is typed (the arithmetic is in the comment
//! beside it), none is read from an `expect`. Where a planted fault bends
//! the figure, the same test shows the typed figure NO LONGER comes out:
//! the test is not one that passes whatever the model does.

mod common;
use common::{expect, file, num, refused, result, run, state, t, transfers};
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

/// 9b at the atom, the arithmetic done here on the pool's own figures. The usual pool
/// (10^9, 10^11) at its average stops at the reserves (1,025,313,763, 102,531,376,354)
/// (tests/clock.rs, where the same function gives the tested model's own figures). A buy
/// leaves Y' = ceil(10^20 / X'): the largest one whose Y' is at or under the limit is
/// 24,688,797 base. A buy the limit cuts gets that much base and pays what takes Y to the
/// limit itself.
#[test]
fn a_pool_leg_ends_at_the_band_to_the_atom() {
    const SB: u128 = 1_025_313_763;
    const SQ: u128 = 102_531_376_354;
    let k = 100_000_000_000_000_000_000u128;
    let after = |x: u128| (x, k.div_ceil(x));
    let (x, y) = after(1_000_000_000 - 24_688_797);
    assert_eq!((x, y), (975_311_203, 102_531_376_337));
    assert!(y <= SQ);
    assert_eq!(after(x - 1).1, 102_531_376_442);
    let (sx, sy) = after(1_000_000_000 + 25_313_763);
    assert_eq!((sx, sy), (SB, 97_531_120_335));

    let v = run("band-edge");
    let got = |n: usize| ["base", "quote", "stopped"].map(|k| num(&result(&v, n)[k]));
    // Exactly to the limit: the whole amount at its cost, nothing stopped.
    assert_eq!(got(4), [24_688_797, y - 100_000_000_000, 0]);
    assert_eq!(got(8), [25_313_763, 100_000_000_000 - sy, 0]);
    // One atom more: the atom stays with the taker, the result says why, and the buyer
    // pays what takes the quote reserve to the limit: 2,531,376,354, 17 more than the cost.
    assert_eq!(got(5), [24_688_797, SQ - 100_000_000_000, 3]);
    assert_eq!(got(9), [25_313_763, 100_000_000_000 - sy, 3]);
    // At the limit the pool trades nothing more that way, and trades back.
    assert_eq!(refused(&v, 6), "nothing done");
    assert_eq!(refused(&v, 7), "nothing done");
    assert_eq!(refused(&v, 10), "nothing done");
    assert_eq!(num(&result(&v, 11)["base"]), 1000);
    let pool = |m: &Model, mk: u32| (m.markets[&mk].x as u128, m.markets[&mk].y as u128);
    let m = state("band-edge", 12);
    assert_eq!(pool(&m, 1), (x, y));
    assert_eq!(pool(&m, 3), (sx, sy));
    assert_eq!(pool(&m, 4), (sx, sy));
    assert_eq!(pool(&at("band-edge", 6, Faults::NONE), 2), (x, SQ));
    // PLANTED (LimitLegByBase): the cut leg pays the cost of its base atoms alone and the
    // quote reserve ends under the limit.
    assert_eq!(
        pool(&at("band-edge", 6, Faults::one(Fault::LimitLegByBase)), 2),
        (x, y)
    );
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

/// 18b's rounding, typed. One slice retires 7 + 11 + 13 = 31 shares of
/// 103,000,000 from a pool of 102,000,000 base and 10,400,980,393 quote:
/// floor(102,000,000 * 31 / 103,000,000) = 30 and
/// floor(10,400,980,393 * 31 / 103,000,000) = 3,130 are put aside. The rows
/// get 6 + 10 + 12 = 28 and 706 + 1,110 + 1,312 = 3,128: 2 and 2 are left,
/// and go to the fee pot with the generation's last row. (The quote pot before: alice's buy
/// of 1,000,000 base cost 100,980,393 and the fee on top, ceil(100,980,393 * 1,000 / 999,000)
/// = 101,082.)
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
            m.s2.markets[&1].exit_due[0],
            m.s2.markets[&1].exit_due[1],
        )
    };
    assert_eq!(pot(8, Faults::NONE), (0, 101_082, 0, 0));
    assert_eq!(
        pot(10, Faults::NONE),
        (0, 101_082, 30 - 6 - 10, 3130 - 706 - 1110)
    );
    assert_eq!(pot(11, Faults::NONE), (2, 101_084, 0, 0));
    // Planted: the last row does not sweep: 2 and 2 stay owed to nobody.
    assert_eq!(
        pot(11, Faults::one(Fault::ExitDustKept)),
        (0, 101_082, 2, 2)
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
            m2.exit_due[0],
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
/// them under `faults`, with the times and C1's own event (8) taken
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
                a.retain(|e| e["name"].as_str() != Some("clockChanged"));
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

/// T0 for stage 2: with the band and the queue open, the same steps a second
/// and five years apart differ only by what C1 does.
#[test]
fn nothing_but_the_clock_depends_on_the_time() {
    assert_eq!(apart(Faults::NONE), None);
    // No vanity: a fill that depends on the block time (planted: levels are
    // hidden from the year 2033 on) parts the two at carol's last sale.
    assert_eq!(apart(Faults::one(Fault::TimeMatters)), Some(13));
}

/// Rule 20, typed: what this build has is BAND | QUEUE = 34; every other bit is `not
/// built`, alone or beside a bit the build has; only `ex` sets them; a bit that is never
/// cleared stays.
/// PLANTED (KeptBitCleared): BAND is cleared.
#[test]
fn the_parts_this_build_has() {
    let mut m = state("clock-average", 1);
    let open = |bits| Action::Two(ex_model::stage2::Action2::SetOpen { bits });
    assert_eq!((m.s2.built, m.s2.open), (35, 2));
    for bits in [4, 8, 16, 64, 39] {
        assert_eq!(m.step(2000, "ex", &open(bits)).unwrap_err(), "not built");
    }
    assert_eq!(m.step(2000, "bob", &open(2)).unwrap_err(), "not owner");
    assert_eq!(m.step(2000, "ex", &open(32)).unwrap_err(), "missing part");
    assert!(m.step(2000, "ex", &open(34)).is_ok());
    m.faults = Faults::one(Fault::KeptBitCleared);
    assert!(m.step(2000, "ex", &open(32)).is_ok());
}

// ----- 2c -------------------------------------------------------------------------

fn check_invariants_of(m: &Model) -> Result<(), String> {
    ex_model::check::check_state(m)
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

/// Rule 4c under stage 2: THE CLOCK STEP MOVES THE PROPORTION BETWEEN A READ AND THE ENTRY
/// (`proportion-enter-clock`). The pool after bob's sale: 103,000,000 base with 3,004 in the
/// base pot, 9,708,737,865 quote; alice waits with 50,000,000 of the 100,000,000 shares. The
/// read for 100,000,000,000 quote: ceil(100,000,000,000 * 103,003,004 / 9,708,737,865) =
/// 1,060,930,942 base. Ten minutes on the clock step's slice retires 34,722 shares; each of
/// the four figures loses its part rounded down: 35,763 of the base (35,763.66), 1 of the base
/// pot (1.04), 3,371,067 of the quote (3,371,067.96): 102,964,237 with 3,003, and
/// 9,705,366,798. The figure: ceil(100,000,000,000 * 102,967,240 / 9,705,366,798) =
/// 1,060,930,949: it ROSE by 7, so `atMost` = the read's answer is `too much`.
#[test]
fn the_clock_step_moves_the_proportion_between_a_read_and_the_entry() {
    let name = "proportion-enter-clock";
    let v = run(name);
    let (first, rose, stale, moved, made) = (3, 4, 5, 7, 8);
    let amount = 100_000_000_000u64;
    let figure = |g: u128, o: u128| (amount as u128 * g).div_ceil(o) as u64;
    let before = figure(103_000_000 + 3_004, 9_708_737_865);
    let after = figure(102_964_237 + 3_003, 9_705_366_798);
    assert_eq!((before, after), (1_060_930_942, 1_060_930_949));
    // The reads: before the block's clock step (also after the refused entry), and after it.
    assert_eq!(
        [first, stale, moved].map(|i| num(result(&v, i)) as u64),
        [before, before, after]
    );
    assert_eq!(refused(&v, rose), "too much");
    let r = result(&v, made);
    assert_eq!(
        [
            &r["sold"]["base"],
            &r["sold"]["quote"],
            &r["bought"]["base"],
            &r["bought"]["quote"],
            &r["fee"]
        ]
        .map(num),
        [0; 5]
    );
    // The figure of the entry, to the atom: one under it is `too much`, it is accepted.
    let m = at(name, rose, Faults::NONE);
    assert_eq!(
        enter_in(&m, 1602, (2, amount, after - 1)).map(|_| ()),
        Err("too much".to_string())
    );
    let r = enter_in(&m, 1602, (2, amount, after)).unwrap();
    assert_eq!((r.sold, r.bought, r.fee), Default::default());
    // PLANTED (EnterFigureStale): the figure read before the clock step is within `atMost`:
    // the refused entry is made, and the step check names it.
    assert!(played(name, rose, Faults::one(Fault::EnterFigureStale)).is_ok());
    assert!(matches!(
        vector::check(&file(name), Faults::one(Fault::EnterFigureStale)),
        Err(vector::Trouble::Invariant(4, text)) if text == "4c: accepted with 1060930949 of the other token, over atMost 1060930942"
    ));
    // PLANTED IN THE CHECK (CheckEnterFromBefore): the entry the rules make, whose own clock
    // step moved the figure, is refused its pass.
    let action = Action::EnterInProportion {
        market: 1,
        token: 2,
        amount,
        at_most: after,
    };
    let check = |faults: Faults| {
        let mut b = m.clone();
        b.faults = faults;
        let (a, out) = b.step(1602, "alice", &action).unwrap();
        ex_model::check::check_step(&b, "alice", &action, &a, &out)
    };
    assert_eq!(check(Faults::NONE), Ok(()));
    assert!(
        matches!(check(Faults::one(Fault::CheckEnterFromBefore)), Err(text) if text.starts_with("4c: the state is not the one enterPool("))
    );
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
            "4c: what stage 2 says of the action (its slices, its events 8 and up) is not what its clock step and enterPool(1000000, 100000000) make".to_string()
        ))
    );
}

/// Rule 4c under stage 2 (run 5, the coordinator's point 6), AT THE BOUND OF THE LIMIT. Vector
/// `proportion-enter-band-edge`, one block: alice's sale leaves the pool at its lower limit
/// (1,025,313,763 base, 97,531,120,335 quote; of the 613,040 base she paid on top, 25,921 are
/// in the fee pot and 587,119 in the surcharge pot); the read says
/// ceil(1,000,000 * 97,531,120,335 / 1,025,926,803) = 95,066,354 quote for 1,000,000 base;
/// bob's buy takes the pool to the upper limit (he pays 5,000,256,019 quote, which takes the
/// reserve to 102,531,376,354 exactly, and 63,774,359 on top: 5,064,025 to the fee pot and
/// 58,710,334 to the surcharge pot: the quote row then holds 102,595,150,713, the base row
/// 975,924,243). The figure is then ceil(1,000,000 * 102,595,150,713 / 975,924,243) =
/// 105,126,143. The bound stated to a caller, the limit's two ends and the most a pool leg
/// pays on top: floor(95,066,354 * 1,050,000 * 1,000,000 / (950,000 * 970,000)) + 1 =
/// 108,323,030. What she pays is the cost of the whole shares her base buys, each of the
/// three figures of a token rounded up by itself: 1,024,668 shares.
#[test]
fn the_figure_rises_by_the_band_and_the_fee_in_a_block() {
    let name = "proportion-enter-band-edge";
    let v = run(name);
    let ceil = |a: u128, b: u128, c: u128| (a * b).div_ceil(c);
    let read = ceil(1_000_000, 97_531_120_335, 1_025_313_763 + 25_921 + 587_119);
    assert_eq!(read, 95_066_354);
    assert_eq!(num(result(&v, 2)), read);
    assert_eq!(
        ["fee", "surcharge", "stopped"].map(|k| num(&result(&v, 1)[k])),
        [613_040, 587_119, 3]
    );
    assert_eq!(
        ["quote", "fee", "surcharge", "stopped"].map(|k| num(&result(&v, 4)[k])),
        [
            102_531_376_354 - 97_531_120_335,
            5_064_025 + 58_710_334,
            58_710_334,
            3
        ]
    );
    assert_eq!(refused(&v, 5), "too much");
    let most = read * 1_050_000 * 1_000_000 / (950_000 * 970_000) + 1;
    assert_eq!(most, 108_323_030);
    assert_eq!(v["steps"][6]["args"]["atMost"], most.to_string());
    // The rows after bob's buy: reserve, fee pot and surcharge pot of each token.
    let base = [1_025_313_763 - 50_002_560, 25_921, 587_119u128];
    let quote = [102_531_376_354, 5_064_025, 58_710_334u128];
    let figure = ceil(1_000_000, quote.iter().sum(), base.iter().sum());
    assert_eq!(figure, 105_126_143);
    // The most shares 1,000,000 base pays for, and what they cost in quote.
    let cost =
        |of: [u128; 3], sh: u128| -> u128 { of.iter().map(|v| ceil(*v, sh, 1_000_000_000)).sum() };
    let shares = 1_024_668;
    assert!(cost(base, shares) <= 1_000_000 && cost(base, shares + 1) > 1_000_000);
    assert_eq!(num(&result(&v, 6)["shares"]), shares);
    assert_eq!(num(&result(&v, 6)["paidIn"]["quote"]), cost(quote, shares));
    assert_eq!(cost(quote, shares), 105_125_969);
    // The figure, to the atom, and under the bound.
    let m = at(name, 5, Faults::NONE);
    assert_eq!(
        enter_in(&m, 1001, (1, 1_000_000, figure as u64 - 1)).map(|_| ()),
        Err("too much".to_string())
    );
    assert!(enter_in(&m, 1001, (1, 1_000_000, figure as u64)).is_ok());
    assert!(figure < most);
    // PLANTED (BandTwice: the limit twice as far): bob's buy ends further and the bound is
    // not kept: the entry with `atMost` at the bound is `too much`.
    let wide = at(name, 5, Faults::one(Fault::BandTwice));
    let mut plain = wide.clone();
    plain.faults = Faults::NONE;
    assert_eq!(
        enter_in(&plain, 1001, (1, 1_000_000, most as u64)).map(|_| ()),
        Err("too much".to_string())
    );
}

/// Part 1 (c): A POOL LEG PAYS BAND BY BAND, the arithmetic done here. The bands are
/// `clock::schedule`'s (tests/clock.rs pins them and the judge holds them to the tested
/// model's). Each part of a leg inside a band pays ceil(part * rate / (10^6 - rate)) on top,
/// of which floor(that * 1,000 / rate) is the market's; the rest is surcharge.
#[test]
fn a_pool_leg_pays_the_rate_of_each_band_it_crosses() {
    use ex_model::clock::{schedule, slow_at};
    let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
    let k = x as u128 * y as u128;
    // What a leg pays on top that takes the reserve handed in from `from` to `to`:
    // all of it, and the surcharge in it.
    let on_top = |base_in: bool, from: u64, to: u64| {
        let sc = schedule(k, slow_at(x, y), 15_490_000, (1_000, 30_000, 0), base_in);
        let (mut fee, mut surcharge) = (0u128, 0u128);
        for (i, (start, rate)) in sc.bands.iter().enumerate() {
            let end = sc.bands.get(i + 1).map_or(u64::MAX, |b| b.0);
            let (a, b) = ((*start).max(from), end.min(to));
            if a < b {
                let f = ((b - a) as u128 * *rate as u128).div_ceil(1_000_000 - *rate as u128);
                fee += f;
                surcharge += f - f * 1_000 / *rate as u128;
            }
        }
        (fee, surcharge)
    };
    // A buy of 4,000,000 base leaves ceil(10^20 / 996,000,000) = 100,401,606,426 quote.
    let y1 = k.div_ceil(996_000_000) as u64;
    assert_eq!(y1, 100_401_606_426);
    assert_eq!(on_top(false, y, y1), (841_448, 439_002));
    let v = run("surcharge-buy");
    assert_eq!(
        ["quote", "fee", "surcharge"].map(|k| num(&result(&v, 1)[k])),
        [(y1 - y) as u128, 841_448, 439_002]
    );
    // A sell of 4,000,000 base takes the base reserve to 1,004,000,000.
    assert_eq!(on_top(true, x, 1_004_000_000), (8_341, 4_333));
    let v = run("surcharge-sell");
    assert_eq!(
        ["fee", "surcharge"].map(|k| num(&result(&v, 1)[k])),
        [8_341, 4_333]
    );
    // The pots after the buy: the market's part in the fee pot, the surcharge in its own.
    let pots = |steps: usize, f: Fault| {
        let m = at("surcharge-buy", steps, Faults::one(f));
        (m.markets[&1].fy, m.markets[&1].sy)
    };
    let m = at("surcharge-buy", 2, Faults::NONE);
    assert_eq!((m.markets[&1].fy, m.markets[&1].sy), (402_446, 439_002));
    // PLANTED (SurchargeToFeePot): all of it in the fee pot.
    assert_eq!(pots(2, Fault::SurchargeToFeePot), (841_448, 0));
    // PLANTED (BandRateOfBandBefore): every band a rate too low.
    assert_ne!(pots(2, Fault::BandRateOfBandBefore), (402_446, 439_002));
    // The second buy of the block starts where the first left the pool, further out.
    assert_eq!(at("surcharge-buy", 3, Faults::NONE).markets[&1].sy, 481_260);
    // PLANTED (BandsFromPool): measured from the pool itself, no leg is ever away from
    // its centre, and nothing pays a surcharge.
    assert_eq!(pots(3, Fault::BandsFromPool).1, 0);
    // PLANTED (CapOnSurchargeAlone): at the cap a leg pays the fee on top of it.
    let capped = |f: Faults| at("surcharge-cap", 3, f).markets[&1].sy;
    assert_eq!(capped(Faults::NONE), 58_710_335);
    assert!(capped(Faults::one(Fault::CapOnSurchargeAlone)) > 58_710_335);
    // PLANTED (SurchargePotLeftOut): a leaver is paid nothing of the pot, which stays whole.
    let left = |f: Faults| at("surcharge-pot-shares", 5, f).markets[&1].sy;
    assert_eq!(
        left(Faults::NONE),
        13_242_269 - 13_242_269 * 500_000_000 / 1_001_010_101
    );
    assert_eq!(left(Faults::NONE), 6_627_816);
    assert_eq!(left(Faults::one(Fault::SurchargePotLeftOut)), 13_242_269);
    // PLANTED (SurchargeEventNotSent): event 9 is missing where the pot moved.
    let said = |f: Faults| {
        vector::write(&file("surcharge-buy"), f).unwrap()["steps"][1]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "surchargeChanged")
    };
    assert!(said(Faults::NONE));
    assert!(!said(Faults::one(Fault::SurchargeEventNotSent)));
}

/// THE MARKET'S FEE IS THE LEAST A POOL LEG PAYS (the owner, 22 Dec, 17:12: "a trade never
/// pays less than the market's fee. Wherever the fee is under the cap this is the same as
/// tested."), by hand on the usual pool (K = 10^20, 1,000,000,000 base and 100,000,000,000
/// quote at the average). What a band charges is the larger of the market's fee and (fee
/// plus surcharge, held to the cap); a leg that hands the pool `a` atoms at `rate` pays
/// ceil(a * rate / (10^6 - rate)) on top, which is `rate` of all it hands over.
#[test]
fn a_pool_leg_never_pays_less_than_the_markets_fee() {
    let k = 100_000_000_000_000_000_000u128;
    let on_top = |a: u128, rate: u128| (a * rate).div_ceil(1_000_000 - rate);
    // A take of a play as the model answers it under `f`: what went to the pool or came
    // from it in quote, all it paid on top, and the surcharge in that.
    let paid = |name: &str, step: usize, f: Faults| {
        let v = vector::write(&file(name), f).unwrap();
        ["quote", "fee", "surcharge"].map(|k| num(&result(&v, step)[k]))
    };
    let off = Faults::one(Fault::FeeFloorOff);

    // (a) `surcharge-fee-over-cap`: a fee of 5% (50,000 ppm), the cap at its default, 3%.
    // Bob buys 1,000,000 base from the average, AWAY from it: the quote reserve goes to
    // ceil(K / 999,000,000) = 100,100,100,101, so the pool gets 100,100,101.
    let y1 = k.div_ceil(999_000_000);
    assert_eq!(y1 - 100_000_000_000, 100_100_101);
    // The fee: ceil(100,100,101 * 50,000 / 950,000) = 5,268,427, which is 5% of the
    // 105,368,528 he hands over. None of it is surcharge.
    assert_eq!(on_top(100_100_101, 50_000), 5_268_427);
    let play = "surcharge-fee-over-cap";
    assert_eq!(paid(play, 1, Faults::NONE), [100_100_101, 5_268_427, 0]);
    // PLANTED (FeeFloorOff): the cap, ceil(100,100,101 * 30,000 / 970,000) = 3,095,880:
    // 3% of 103,195,981, less than the market's fee.
    assert_eq!(on_top(100_100_101, 30_000), 3_095_880);
    assert_eq!(paid(play, 1, off), [100_100_101, 3_095_880, 0]);
    // His sell of 500,000 back TOWARD the average pays the fee whatever the least is:
    // ceil(500,000 * 50,000 / 950,000) = 26,316 base, for y1 - ceil(K / 999,500,000) quote.
    let y2 = k.div_ceil(999_500_000);
    assert_eq!((y2, y1 - y2), (100_050_025_013, 50_075_088));
    assert_eq!(paid(play, 2, Faults::NONE), [50_075_088, 26_316, 0]);
    assert_eq!(paid(play, 2, off), [50_075_088, 26_316, 0]);
    // FAR OUT it is the fee still: 10,000,000 base more take the quote reserve to
    // ceil(K / 989,500,000) = 101,061,141,991, 1.06% over the average (a market at the
    // usual fee is at its cap from 0.72% on). The pool gets 1,011,116,978 and he pays
    // ceil(1,011,116,978 * 50,000 / 950,000) = 53,216,684 on top, no surcharge.
    let y3 = k.div_ceil(989_500_000);
    assert_eq!((y3, y3 - y2), (101_061_141_991, 1_011_116_978));
    assert_eq!(on_top(1_011_116_978, 50_000), 53_216_684);
    assert_eq!(paid(play, 3, Faults::NONE), [1_011_116_978, 53_216_684, 0]);
    // PLANTED (FeeFloorOff): the cap again, ceil(1,011,116,978 * 30,000 / 970,000).
    assert_eq!(on_top(1_011_116_978, 30_000), 31_271_660);
    assert_eq!(paid(play, 3, off), [1_011_116_978, 31_271_660, 0]);
    // All of it is the market's: the fee pots hold it, the surcharge pots nothing.
    let pots = |name: &str, steps: usize, f: Faults| {
        let m = at(name, steps, f);
        let m = &m.markets[&1];
        (m.fx, m.fy, m.sx, m.sy)
    };
    assert_eq!(
        pots(play, 4, Faults::NONE),
        (26_316, 5_268_427 + 53_216_684, 0, 0)
    );
    assert_eq!(pots(play, 4, off), (26_316, 3_095_880 + 31_271_660, 0, 0));

    // A CAP SET UNDER THE FEE, 0 included (`surcharge-cap-under-fee`: the usual fee, 1,000
    // ppm, and `surchargeCapPpm` set to 0): the fee. The same first buy pays
    // ceil(100,100,101 * 1,000 / 999,000) = 100,201.
    let play = "surcharge-cap-under-fee";
    assert_eq!(on_top(100_100_101, 1_000), 100_201);
    assert_eq!(paid(play, 2, Faults::NONE), [100_100_101, 100_201, 0]);
    // PLANTED (FeeFloorOff): a cap of nothing is the rate, and the buy pays nothing on top.
    assert_eq!(paid(play, 2, off), [100_100_101, 0, 0]);
    // Far out: 10,000,000 more, the quote reserve to ceil(K / 989,000,000) =
    // 101,112,234,581: ceil(1,012,134,480 * 1,000 / 999,000) = 1,013,148 on top.
    let y4 = k.div_ceil(989_000_000);
    assert_eq!((y4, y4 - y1), (101_112_234_581, 1_012_134_480));
    assert_eq!(on_top(1_012_134_480, 1_000), 1_013_148);
    assert_eq!(paid(play, 3, Faults::NONE), [1_012_134_480, 1_013_148, 0]);
    assert_eq!(paid(play, 3, off), [1_012_134_480, 0, 0]);
    // The sell back toward the average: ceil(500,000 * 1,000 / 999,000) = 501 base.
    let y5 = k.div_ceil(989_500_000);
    assert_eq!(paid(play, 4, Faults::NONE), [y4 - y5, 501, 0]);
    assert_eq!(paid(play, 4, off), [y4 - y5, 501, 0]);
    assert_eq!(
        pots(play, 5, Faults::NONE),
        (501, 100_201 + 1_013_148, 0, 0)
    );
    assert_eq!(pots(play, 5, off), (501, 0, 0, 0));

    // (b) WHERE THE FEE IS AT OR UNDER THE CAP NOTHING MOVES: the least is the fee, which
    // such a band pays anyway. `surcharge-buy`'s first buy (fee 1,000 ppm, cap 30,000) pays
    // what `a_pool_leg_pays_the_rate_of_each_band_it_crosses` works out, 841,448 with
    // 439,002 of surcharge, with the least and without it.
    let play = "surcharge-buy";
    assert_eq!(paid(play, 1, Faults::NONE), [401_606_426, 841_448, 439_002]);
    assert_eq!(paid(play, 1, off), [401_606_426, 841_448, 439_002]);
    // PLANTED (FeeFloorAtCap): the least is the cap, and a fee under it is raised to it:
    // every atom beyond the average pays 30,000 ppm, ceil(401,606,426 * 30,000 / 970,000) =
    // 12,420,818 on top, of which floor(12,420,818 * 1,000 / 30,000) = 414,027 is the
    // market's and the other 12,006,791 surcharge.
    assert_eq!(on_top(401_606_426, 30_000), 12_420_818);
    assert_eq!(
        paid(play, 1, Faults::one(Fault::FeeFloorAtCap)),
        [401_606_426, 12_420_818, 12_420_818 - 414_027]
    );
}

/// Part 1 (c): THE HAND-OVER THAT KNOWS THE FEE, by hand. Before an ask at 101 the usual
/// pool (K = 10^20) is left at the base reserve isqrt(floor(floor(K / 101) * 999,000 /
/// (10^6 - rate))) + 1, where `rate` is what the pool's band charges there.
#[test]
fn the_pool_is_left_for_an_order_where_its_band_charges_more() {
    use ex_model::clock::{schedule, slow_at};
    let k = 100_000_000_000_000_000_000u128;
    let q = k / 101;
    assert_eq!(q, 990_099_009_900_990_099);
    // `root`: the reserve is isqrt(v) + 1.
    let root = |v: u128, l: u128| (l - 1) * (l - 1) <= v && v < l * l;
    // By the price alone: 995,037,191. Where the band charges 4,000 ppm: 996,534,614.
    assert!(root(q, 995_037_191));
    assert!(root(q * 999_000 / 996_000, 996_534_614));
    // The pool after the take (the vector's third step).
    let at2 = |name: &str, f: Faults| at(name, 3, f).markets[&1].clone();
    let m = at2("surcharge-hand-over", Faults::NONE);
    assert_eq!((m.x, m.y), (996_534_614, 100_347_743_667));
    // The band the pool stands in there does charge 4,000 ppm, and the quote reserve is
    // what the kept product leaves beside that base reserve.
    let slow = slow_at(1_000_000_000, 100_000_000_000);
    let bands = schedule(k, slow, 15_490_000, (1_000, 30_000, 0), false);
    assert_eq!(bands.at(m.y - 1).0, 4_000);
    assert_eq!(k.div_ceil(996_534_614), 100_347_743_667);
    // The rest of bob's 4,500,000 came from carol's ask.
    let v = run("surcharge-hand-over");
    assert_eq!(num(&result(&v, 2)["levels"]), 1);
    // PLANTED (HandOverByPrice): all of it through the pool, carol not reached.
    let m = at2("surcharge-hand-over", Faults::one(Fault::HandOverByPrice));
    assert_eq!(m.x, 1_000_000_000 - 4_500_000);
    // A sell before a bid at 99: the limit is the quote reserve isqrt(floor(K * 99 * 999,000
    // / 996,000)) + 1 = 99,648,478,549; the leg hands base in up to the reserve
    // ceil(K / limit) = 1,003,527,615, which leaves ceil(K / 1,003,527,615) quote.
    assert!(root(k * 99 * 999_000 / 996_000, 99_648_478_549));
    assert_eq!(k.div_ceil(99_648_478_549), 1_003_527_615);
    assert_eq!(k.div_ceil(1_003_527_615), 99_648_478_533);
    let m = at2("surcharge-hand-over-bid", Faults::NONE);
    assert_eq!((m.x, m.y), (1_003_527_615, 99_648_478_533));
    let m = at2(
        "surcharge-hand-over-bid",
        Faults::one(Fault::HandOverByPrice),
    );
    assert_eq!(m.x, 1_000_000_000 + 4_500_000);
    // An entry's conversion is left for the order at the same reserve: the pool's base
    // after the entry less what the entry paid in.
    let entered = |f: Faults| {
        let v = vector::write(&file("surcharge-enter-hand-over"), f).unwrap();
        let r = result(&v, 2);
        let m = at("surcharge-enter-hand-over", 3, f);
        (
            m.markets[&1].x - num(&r["paidIn"]["base"]) as u64,
            num(&r["levels"]),
        )
    };
    assert_eq!(entered(Faults::NONE), (996_534_614, 1));
    // PLANTED (EnterHandOverByPrice): the pool goes on past it, at its bands' rates.
    assert!(entered(Faults::one(Fault::EnterHandOverByPrice)).0 < 996_534_614);
}

/// Part 1 (d): the grid's refusals as the vectors hold them, and each plant's.
#[test]
fn an_order_off_the_coarser_grid_is_refused() {
    let told = |name: &str, step: usize, f: Faults| {
        let v = vector::write(&file(name), f).unwrap();
        v["steps"][step]["expect"]["refused"]
            .as_str()
            .map(str::to_string)
    };
    let grid = Some("not on the grid at this distance from the average".to_string());
    // 100.125 rests, 105.5 is refused, 106 rests; 94.5 is refused twice, 94 rests.
    assert_eq!(
        [1, 2, 3, 4, 5, 6].map(|i| told("grid-far", i, Faults::NONE)),
        [None, grid.clone(), None, grid.clone(), grid.clone(), None]
    );
    // PLANTED (GridOneBitMore): 844 is a multiple of 4, and rests.
    assert_eq!(
        told("grid-far", 2, Faults::one(Fault::GridOneBitMore)),
        None
    );
    // PLANTED (GridNearToo): 801 is odd, and is refused beside the average.
    assert_eq!(told("grid-far", 1, Faults::one(Fault::GridNearToo)), grid);
    // From the average, not from the pool (PLANTED: GridFromPool).
    assert_eq!(told("grid-from-the-average", 2, Faults::NONE), grid);
    assert_eq!(
        told("grid-from-the-average", 2, Faults::one(Fault::GridFromPool)),
        None
    );
    // With bit 2 closed there is no such grid.
    assert_eq!(told("grid-closed", 1, Faults::NONE), None);
}

/// AN ORDER RESTING PAST THE POOL'S STOP (found by the service's builder), by hand. Carol's
/// ask at 110 rests further out than the pool goes at any band's rate. The pool's part of
/// bob's buy is the take `band-beyond-toward` begins with, to the atom; the ask is then
/// taken whole with the pool standing at its limit: 5,000,000 at 110 is 550,000,000, and
/// the market's fee on top of it ceil(550,000,000 * 1,000 / 999,000) = 550,551.
#[test]
fn an_order_past_the_pools_stop_is_taken_with_the_pool_at_its_limit() {
    let take = |name: &str, step: usize, f: Faults| {
        let v = vector::write(&file(name), f).unwrap();
        let r = result(&v, step);
        ["base", "quote", "fee", "levels", "stopped", "surcharge"].map(|k| num(&r[k]))
    };
    let pool = take("band-beyond-toward", 1, Faults::NONE);
    assert_eq!(
        pool,
        [24_688_797, 2_531_376_354, 61_303_008, 0, 3, 58_710_334]
    );
    let on_top = (550_000_000u128 * 1_000).div_ceil(999_000);
    assert_eq!(
        take("band-level-past-stop", 4, Faults::NONE),
        [
            pool[0] + 5_000_000,
            pool[1] + 550_000_000,
            pool[2] + on_top,
            1,
            3,
            pool[5]
        ]
    );
    // PLANTED (LevelLegStopsAfterCut): the take ends where the pool stops, carol not reached.
    let cut = Faults::one(Fault::LevelLegStopsAfterCut);
    assert_eq!(take("band-level-past-stop", 4, cut), pool);
    // The sell in market 2 (fee 1,001). The plant leaves the pool's part alone: base up to
    // the reserve 1,025,313,763. On it dave's bid at 90 whole: 5,000,000 for 450,000,000,
    // and the market's fee in base, ceil(5,000,000 * 1,001 / 998,999) = 5,011.
    let pool = take("band-level-past-stop", 5, cut);
    assert_eq!(
        [pool[0], pool[1], pool[3], pool[4]],
        [25_313_763, 2_468_879_665, 0, 3]
    );
    let on_top = (5_000_000u128 * 1_001).div_ceil(998_999);
    assert_eq!(
        take("band-level-past-stop", 5, Faults::NONE),
        [
            pool[0] + 5_000_000,
            pool[1] + 450_000_000,
            pool[2] + on_top,
            1,
            3,
            pool[5]
        ]
    );
}

/// A TAKE THE LEVEL LIMIT ENDS WITH BASE LEFT says `stopped` 1 (found by the service's
/// builder), by hand. Protections closed, K = 10^20, asks of 1,000,000 at 101 and at 102,
/// two levels a take. The pool is left for an ask at p at the base reserve isqrt(floor(K /
/// p)) + 1: 995,037,191, then 990,147,543. After the second ask the take ends: the pool gave
/// 1,000,000,000 - 990,147,543 base for ceil(K / 990,147,543) - 100,000,000,000 quote, carol
/// 2,000,000 for 101,000,000 + 102,000,000: 11,852,457 base for 1,198,049,382.
#[test]
fn a_take_the_level_limit_ends_says_so() {
    let k = 100_000_000_000_000_000_000u128;
    let root = |v: u128, l: u128| (l - 1) * (l - 1) <= v && v < l * l;
    assert!(root(k / 102, 990_147_543));
    let take = |name: &str, f: Faults| {
        let v = vector::write(&file(name), f).unwrap();
        let r = result(&v, 3);
        ["base", "quote", "levels", "stopped"].map(|k| num(&r[k]))
    };
    let paid = |reserve: u128| k.div_ceil(reserve) - 100_000_000_000 + 203_000_000;
    let ended = [1_000_000_000 - 990_147_543 + 2_000_000, paid(990_147_543)];
    assert_eq!(
        take("stopped-level-limit", Faults::NONE),
        [ended[0], ended[1], 2, 1]
    );
    assert_eq!(
        at("stopped-level-limit", 4, Faults::NONE).markets[&1].x,
        990_147_543
    );
    // PLANTED (LevelLimitNotSaid): the same take, and `stopped` 0.
    assert_eq!(
        take("stopped-level-limit", Faults::one(Fault::LevelLimitNotSaid)),
        [ended[0], ended[1], 2, 0]
    );
    // With the 32 levels a configuration begins with, the pool goes on after the second ask,
    // to the reserve 989,000,000: the take is whole, 13,000,000 for 1,315,234,581.
    let whole = [13_000_000, paid(989_000_000), 2, 0];
    assert_eq!(take("stopped-level-limit-enough", Faults::NONE), whole);
    // PLANTED (LevelLimitOffByOne): two levels a take are three, and the first is whole too.
    assert_eq!(
        take(
            "stopped-level-limit",
            Faults::one(Fault::LevelLimitOffByOne)
        ),
        whole
    );
}

/// The state by hand of the two tests below: `proportion-enter-clock` as carol's first entry
/// finds it (alice waits with 50,000,000 shares, ten minutes are due), with the queue's count
/// of retired shares put at the end of a u64. No play makes it (the count is under the
/// shares issued). There the clock step's slice cannot add its 34,722: `overflow`.
fn clock_step_refused(faults: Faults) -> Model {
    let mut m = at("proportion-enter-clock", 4, Faults::NONE);
    m.s2.markets.get_mut(&1).unwrap().queue.retired = u64::MAX;
    m.faults = faults;
    m
}

/// THE STEP CHECK'S LINE NO PLAY REACHES: an entry in proportion ACCEPTED where the plain
/// rules refuse its clock step fails the check loudly, by its own words. The engine's own
/// first half IS those rules, so no play reaches the line; a state made by hand with a build
/// that bends the clock step does: one that burns at the slice (BurnAtSlice) never adds to
/// the count, so it accepts the entry.
/// PLANTED IN THE CHECK (CheckEntryRefusedQuiet): the line is quiet again.
#[test]
fn an_entry_accepted_where_its_clock_step_is_refused_fails_the_check_loudly() {
    let action = Action::EnterInProportion {
        market: 1,
        token: 2,
        amount: 100_000_000_000,
        at_most: u64::MAX,
    };
    let by_hand = |faults: Faults| {
        let before = clock_step_refused(faults);
        let (after, out) = before.step(1602, "carol", &action)?;
        Ok::<_, String>(ex_model::check::check_step(
            &before, "carol", &action, &after, &out,
        ))
    };
    assert_eq!(by_hand(Faults::NONE), Err("overflow".to_string()));
    let loud = Ok(Err("4c: accepted where its clock step is refused `overflow` (no play reaches this; a state made by hand does)".to_string()));
    let bent = Faults::one(Fault::BurnAtSlice);
    assert_eq!(by_hand(bent), loud);
    assert_ne!(by_hand(bent.with(Fault::CheckEntryRefusedQuiet)), loud);
}

/// Rule 4c under stage 2: what an entry in proportion refuses before anything of stage 2
/// (`no market`, `not this market's token`, `zero amount`) comes before its clock step. A
/// STATE BY HAND, the only kind where the clock step refuses (`clock_step_refused`).
/// PLANTED (EnterClockBeforeChecks): the clock step first: `overflow` where the rule says
/// `not this market's token` and `zero amount`.
#[test]
fn an_entry_in_proportion_refuses_its_question_before_its_clock_step() {
    let ask = |faults: Faults, market: u32, token: u32, amount: u64| {
        let action = Action::EnterInProportion {
            market,
            token,
            amount,
            at_most: u64::MAX,
        };
        clock_step_refused(faults)
            .step(1602, "carol", &action)
            .map(|_| ())
            .unwrap_err()
    };
    let planted = Faults::one(Fault::EnterClockBeforeChecks);
    assert_eq!(ask(Faults::NONE, 99, 2, 5), "no market");
    assert_eq!(ask(Faults::NONE, 1, 99, 5), "not this market's token");
    assert_eq!(ask(Faults::NONE, 1, 2, 0), "zero amount");
    assert_eq!(ask(Faults::NONE, 1, 2, 5), "overflow");
    assert_eq!(ask(planted, 1, 99, 5), "overflow");
    assert_eq!(ask(planted, 1, 2, 0), "overflow");
}

/// THE CLOCK STEP OF AN EMPTIED POOL REFUSES; IT DOES NOT STOP THE PROGRAM. The average is
/// a logarithm of the two reserves, and of an emptied reserve there is none. No play empties
/// one (stage 1 keeps an atom of each): A STATE BY HAND does, `clock-average` after its two
/// takes with one reserve put at nothing, and so does a build with stage 1's planted
/// MinPoolIgnored, which the stress crate plays (`every_planted_fault_is_found_by_its_
/// strategy`). A second later the clock step is due: the action is refused `overflow`, as
/// arithmetic that does not hold is. A build without that line stops in the logarithm's own
/// assertion, and this test is red by it.
#[test]
fn the_clock_step_of_an_emptied_pool_refuses() {
    let poke = Action::Two(ex_model::stage2::Action2::Poke { market: 1 });
    for base in [true, false] {
        let mut m = at("clock-average", 3, Faults::NONE);
        let mk = m.markets.get_mut(&1).unwrap();
        if base {
            mk.x = 0;
        } else {
            mk.y = 0;
        }
        let answer = m.step(1012, "dave", &poke).map(|_| ());
        assert_eq!(answer, Err("overflow".to_string()), "base emptied: {base}");
    }
}

/// THE FIRST SAMPLE OF A MARKET MADE BETWEEN TWO WHOLE SAMPLES (the coordinator's ruling of
/// 20 Dec): the running sum starts as if the pool had stood at its first price since the
/// sample began. `clock-first-sample`: the market is made at 1,190, ten seconds before the
/// sample's end; a take at 1,195; a poke at 1,200 ends the sample. The sample is the price
/// weighted by the seconds it stood, the variance that of the small change, the deviation
/// at its floor of 0.25%.
/// PLANTED (FirstSampleFromNothing): the sum starts at nothing: a first sample thirty times
/// too low, and one deviation many times the price. The step check says so where the market
/// is made.
#[test]
fn a_market_made_between_two_samples_counts_the_time_gone() {
    let figures = |faults| {
        let m = at("clock-first-sample", 3, faults);
        let m2 = &m.s2.markets[&1];
        (
            m2.dev.sample,
            m2.dev.variance,
            m2.dev.one(m2.params.deviation_floor_ppm),
        )
    };
    assert_eq!(
        figures(Faults::NONE),
        (28_536_180_366, 89_322_405_560, 15_490_000)
    );
    let planted = Faults::one(Fault::FirstSampleFromNothing);
    // 952,206,813 is a thirtieth of the price's logarithm; one deviation of 27,582,938,241
    // is 6.4 doublings, the price 86 times over.
    assert_eq!(
        figures(planted),
        (952_206_813, 63_401_540_171_832_170_866, 27_582_938_241)
    );
    assert_eq!(checked("clock-first-sample", 0, Faults::NONE), Ok(Ok(())));
    assert_eq!(
        checked("clock-first-sample", 0, planted),
        Ok(Err("C2: market 1 is made with the average 1870079266324480 and the deviation's figures Deviation { variance: 0, sample: 28535145055, sum: 0 }; its pool gives 1870079266324480 and Deviation { variance: 0, sample: 28535145055, sum: 8275192065950 }".to_string()))
    );
}

/// C2: the clock step moves the deviation's three figures with the average, from the same
/// price over the same gap; the step check works them again from the state before.
/// PLANTED (DeviationNotStepped): they stay as they were.
#[test]
fn the_clock_step_moves_the_deviation() {
    let planted = Faults::one(Fault::DeviationNotStepped);
    assert_eq!(checked("clock-first-sample", 3, Faults::NONE), Ok(Ok(())));
    let said = checked("clock-first-sample", 3, planted)
        .unwrap()
        .unwrap_err();
    assert!(
        said.starts_with("C2: market 1: the deviation's figures are Deviation { variance: 89322405560, sample: 28536180366, sum: 0 } after a gap of 300 s"),
        "{said}"
    );
}
