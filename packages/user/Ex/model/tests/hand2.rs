//! Stage 2 (2a, 2b, 2f): figures worked out by hand against what the MODEL
//! answers now. Every number is typed (the arithmetic is in the comment
//! beside it), none is read from an `expect`. Where a planted fault bends
//! the figure, the same test shows the typed figure NO LONGER comes out:
//! the test is not one that passes whatever the model does.

mod common;
use common::{file, num, refused, result, run, state, t, transfers};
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
        if let Ok((next, _)) = m.step(step["time"].as_u64().unwrap() as u32, step["sender"].as_str().unwrap(), &act) {
            m = next;
        }
    }
    m
}

const ANY_BUY: Ratio = Ratio { quote: u64::MAX, base: 1 };
const ANY_SELL: Ratio = Ratio { quote: 1, base: u64::MAX };

/// actions-2.md section 7, rule 18s: T = 100,000,000 shares, 600 s,
/// qcarry = 0: num = 50,000 * 100,000,000 * 600 = 3 * 10^15;
/// 3 * 10^15 / (86,400 * 10^6) = 34,722 and 19,200,000,000 over.
#[test]
fn the_pinned_exit_slice() {
    assert_eq!(50_000u128 * 100_000_000 * 600, 3_000_000_000_000_000);
    assert_eq!(3_000_000_000_000_000u128 - 34_722 * 86_400_000_000, 19_200_000_000);
    let pin = |faults| {
        let m = at("exit-queue-pin", 4, faults);
        let q = &m.s2.markets[&1].queue;
        (q.retired, q.qcarry, q.paid_at)
    };
    assert_eq!(pin(Faults::NONE), (34_722, 19_200_000_000, 1601));
    assert_ne!(pin(Faults::one(Fault::ExitNoCarry)), (34_722, 19_200_000_000, 1601));

    let m = state("exit-queue-pin", 4);
    let (pool, gen) = (&m.markets[&1], &m.s2.markets[&1].queue.gens[&1]);
    // Both reserves fall by 34,722 / 100,000,000: 34,722 base, 3,472,200 quote. The price stays 100.
    assert_eq!((pool.x, pool.y, pool.t), (99_965_278, 9_996_527_800, 99_965_278));
    // QS = 50,000,000 * 2^32. qacc: 34,722 * 2^64 / QS = 34,722 * 85.89934592 = 2,982,597.08;
    // 3,472,200 * 85.89934592 = 298,259,708.9.
    assert_eq!((gen.qr, gen.qs, gen.acc, gen.due), (49_965_278, 50_000_000u128 << 32, [2_982_597, 298_259_708], [34_722, 3_472_200]));
    // Alice may claim floor(stake * qacc / 2^64): 2,982,597 / 85.89934592 = 34,721.99; 3,472,199.98.
    assert_eq!(m.s2.exit_figures("alice", 1), Some((49_965_278, [34_721, 3_472_199])));
    // The supply still counts the retired shares; the queue's row holds waiting + retired.
    assert_eq!(m.ledger.balance(&ex_model::Address::queue(1), pool.share_token), 50_000_000);

    // One second later: 50,000 * 99,965,278 + 19,200,000,000 = 5,017,463,900,000:
    // 58 shares and 6,263,900,000 over.
    assert_eq!(50_000u128 * 99_965_278 + 19_200_000_000 - 58 * 86_400_000_000, 6_263_900_000);
    let m = state("exit-queue-pin", 5);
    let q = &m.s2.markets[&1].queue;
    assert_eq!((q.retired, q.qcarry, q.paid_at), (34_780, 6_263_900_000, 1602));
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
    let retired = |faults| (0..12).map(|i| at("exit-queue-small-pool", 3 + i, faults).s2.markets[&1].queue.retired).collect::<Vec<u64>>();
    assert_eq!(retired(Faults::NONE), [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6]);
    // Whole shares only: never paid.
    assert_eq!(retired(Faults::one(Fault::ExitNoCarry)), [0; 12]);
    assert_eq!(state("exit-queue-small-pool", 14).s2.markets[&1].queue.qcarry, 81_598_350_000);
}

/// 600 slices of 1 s against one of 600 s, each worked here by the rule
/// itself: the carry loses no fraction; the 6 shares between them are the
/// rule's (each slice is of the shares the pool has THEN).
#[test]
fn six_hundred_slices_of_a_second() {
    let (mut shares, mut carry, mut gone) = (100_000_000u128, 0u128, 0u128);
    for _ in 0..600 {
        let num = 50_000 * shares + carry;
        (carry, shares, gone) = (num % 86_400_000_000, shares - num / 86_400_000_000, gone + num / 86_400_000_000);
    }
    assert_eq!(gone, 34_716);
    let m = state("exit-queue-steps-equal", 605);
    assert_eq!((m.s2.markets[&1].queue.retired, m.s2.markets[&2].queue.retired), (34_716, 34_722));
    assert_eq!(m.s2.markets[&1].queue.qcarry as u128, carry);
    // A day's gap pays 600 seconds' worth, no more.
    let gap = |faults| at("exit-queue-gap-cap", 3, faults).s2.markets[&1].queue.retired;
    assert_eq!(gap(Faults::NONE), 34_722);
    // 50,000 ppm of 100,000,000 shares for the whole day.
    assert_eq!(gap(Faults::one(Fault::SliceIgnoresGapCap)), 5_000_000);
}

/// 9b at the atom, the arithmetic done here on the pool's own figures. The
/// usual pool (10^9, 10^11) at its average has the reference reserves
/// (999,999,999, 99,999,999,995) (tests/clock.rs). A buy leaves
/// Y' = ceil(10^20 / X'); the largest buy inside 5% is 24,099,927 base.
#[test]
fn a_pool_leg_ends_at_the_band_to_the_atom() {
    const RB: u128 = 999_999_999;
    const RQ: u128 = 99_999_999_995;
    let k = 100_000_000_000_000_000_000u128;
    let buy_inside = |x: u128, y: u128| y * RB * 1_000_000 <= x * RQ * 1_050_000;
    let sell_inside = |x: u128, y: u128| y * RB * 1_000_000 >= x * RQ * 950_000;
    let after = |x: u128| (x, k.div_ceil(x));
    let (x, y) = after(1_000_000_000 - 24_099_927);
    assert_eq!((x, y), (975_900_073, 102_469_507_655));
    assert!(buy_inside(x, y) && !buy_inside(after(x - 1).0, after(x - 1).1));
    let (sx, sy) = after(1_000_000_000 + 25_978_351);
    assert_eq!((sx, sy), (1_025_978_351, 97_467_943_552));
    assert!(sell_inside(sx, sy) && !sell_inside(after(sx + 1).0, after(sx + 1).1));

    let v = run("band-edge");
    // Exactly to the band: the whole amount, nothing stopped.
    assert_eq!([num(&result(&v, 4)["base"]), num(&result(&v, 4)["stopped"])], [24_099_927, 0]);
    assert_eq!([num(&result(&v, 8)["base"]), num(&result(&v, 8)["stopped"])], [25_978_351, 0]);
    // One atom more: the atom stays with the taker and the result says why.
    assert_eq!([num(&result(&v, 5)["base"]), num(&result(&v, 5)["stopped"])], [24_099_927, 3]);
    assert_eq!([num(&result(&v, 9)["base"]), num(&result(&v, 9)["stopped"])], [25_978_351, 3]);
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
    assert_ne!(m.step(1001, "bob", &Action::Take { market: 1, mode: 0, side: 0, amount: 1, worst_price: ANY_BUY, at_least: 0 }).map(|_| ()), Err("nothing done".into()));
}

/// 9b's second bound, `R[t] >= SD[t]`: nothing can be lent in this build,
/// so the debt is SET here (a state no action reaches yet; 2c makes it).
/// With 1,000,000 base of the pool's 1,000,000,000 not lent, a buy of
/// 5,000,000 gets 1,000,000 and the result says 3; and so for quote.
#[test]
fn a_pool_leg_never_pays_out_what_is_lent() {
    let mut m = state("clock-average", 1);
    m.s2.markets.get_mut(&1).unwrap().debt[0].sd = 999_000_000;
    m.s2.markets.get_mut(&1).unwrap().debt[1].sd = 99_990_000_000;
    let buy = Action::Take { market: 1, mode: 0, side: 0, amount: 5_000_000, worst_price: ANY_BUY, at_least: 0 };
    let (next, out) = m.step(1001, "bob", &buy).unwrap();
    let Answer::Take(r) = &out.result else { panic!("a take") };
    assert_eq!((r.base, next.markets[&1].x, out.more.take.map(|t| t.stopped)), (1_000_000, 999_000_000, Some(3)));
    // A sell pays out quote: 10,000,000 of it is not lent.
    let sell = Action::Take { market: 1, mode: 0, side: 1, amount: 5_000_000, worst_price: ANY_SELL, at_least: 0 };
    let (next, out) = m.step(1001, "bob", &sell).unwrap();
    assert!(next.markets[&1].y >= 99_990_000_000 && next.markets[&1].y < 99_990_000_000 + 200, "{}", next.markets[&1].y);
    assert_eq!(out.more.take.map(|t| t.stopped), Some(3));
    // Planted: the leg ignores what is lent; the step check reports it.
    m.faults = Faults::one(Fault::LegIgnoresLent);
    let (next, out) = m.step(1001, "bob", &buy).unwrap();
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
    let take = Action::Take { market: 1, mode: 0, side: 0, amount: 700_000, worst_price: Ratio { quote: 801, base: 8 }, at_least: 0 };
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
    assert_eq!(transfers(&v, 2), vec![t("ex.bob.17.1", "ex.ex.18.1", 2, "62542895"), t("ex.ex.18.1", "ex.bob.17.1", 1, "624414")]);
    let m = state("m-take-from-margin", 3);
    assert_eq!(m.s2.positions[&("bob".to_string(), 1)].held, [624_414, 137_457_105]);
    // A level too: 1,000 at 100.25 costs 100,250, paid to the level's proceeds from MARGIN.
    assert_eq!(transfers(&v, 4)[..2], [t("ex.ex.19.4315743010", "ex.bob.17.1", 1, "1000"), t("ex.bob.17.1", "ex.ex.22.1", 2, "100250")]);
    // Planted: the delivery goes to SPOT; the wall's check reports it.
    let mut m = state("m-take-from-margin", 2);
    m.faults = Faults::one(Fault::MarginDeliveryToSpot);
    let take = Action::Take { market: 1, mode: 1, side: 0, amount: 1_000_000, worst_price: Ratio { quote: 801, base: 8 }, at_least: 0 };
    let (next, out) = m.step(1002, "bob", &take).unwrap();
    assert!(check_invariants(&m, "bob", &take, &next, &out).unwrap_err().starts_with("I10"));
}

/// M1 and rule 23, typed: 300 from the owner's wallet and 200 from a
/// stranger's are in the row and not in `held` until an action of the
/// owner counts them, once: 500. A stranger's `credit` counts nothing of
/// bob's: 50 more wait until bob moves, then 550 can leave and 551 cannot.
#[test]
fn deposits_are_counted_by_reading_the_row() {
    let held = |steps| state("m-credit-deposits", steps).s2.positions.get(&("bob".to_string(), 1)).map_or([0, 0], |p| p.held);
    let row = |steps| state("m-credit-deposits", steps).ledger.balance(&ex_model::Address::margin("bob", 1), 1);
    assert_eq!((held(7), row(7)), ([0, 0], 500));
    assert_eq!((held(8), row(8)), ([500, 0], 500));
    assert_eq!((held(9), row(9)), ([500, 0], 500));
    assert_eq!((held(11), row(11)), ([500, 0], 550));
    let v = run("m-credit-deposits");
    assert_eq!(refused(&v, 11), "insufficient funds");
    assert_eq!(transfers(&v, 12), vec![t("ex.bob.17.1", "ex.bob.16.0", 1, "550")]);
    // Planted: `held` not lowered by the move out: it stays at what the row
    // no longer holds.
    let m = at("m-credit-deposits", 13, Faults::one(Fault::MoveKeepsHeld));
    assert_ne!(m.s2.positions.get(&("bob".to_string(), 1)).map_or([0, 0], |p| p.held), [0, 0]);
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
    let paid = |step| transfers(&v, step)[..2].iter().map(|x| x.3.parse::<u64>().unwrap()).collect::<Vec<u64>>();
    assert_eq!([paid(8), paid(9), paid(10)], [vec![6, 706], vec![10, 1110], vec![12, 1312]]);
    let pot = |steps, faults| {
        let m = at("exit-claim-dust", steps, faults);
        (m.markets[&1].fx, m.markets[&1].fy, m.s2.markets[&1].debt[0].exit_due, m.s2.markets[&1].debt[1].exit_due)
    };
    assert_eq!(pot(8, Faults::NONE), (0, 100_981, 0, 0));
    assert_eq!(pot(10, Faults::NONE), (0, 100_981, 30 - 6 - 10, 3130 - 706 - 1110));
    assert_eq!(pot(11, Faults::NONE), (2, 100_983, 0, 0));
    // Planted: the last row does not sweep: 2 and 2 stay owed to nobody.
    assert_eq!(pot(11, Faults::one(Fault::ExitDustKept)), (0, 100_981, 2, 2));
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
        (p.x, p.y, p.t, m2.queue.retired, m2.debt[0].exit_due, m.ledger.tokens[&p.share_token].supply)
    };
    assert_eq!(figures(2, Faults::NONE), (100_000_000, 10_000_000_000, 100_000_000, 0, 0, 100_000_000));
    assert_eq!(figures(3, Faults::NONE), (100_000_000, 10_000_000_000, 100_000_000, 1_000_000, 1_000_000, 101_000_000));
    // 60,000,000 more: 49,000,000 net, 11,000,000 are new shares of the pool.
    assert_eq!(figures(4, Faults::NONE), (111_000_000, 11_100_000_000, 111_000_000, 50_000_000, 50_000_000, 161_000_000));
    assert_ne!(figures(3, Faults::one(Fault::EntrantMintedTwice)), figures(3, Faults::NONE));
    // Alice is paid 49,999,999 and 5,000,000,000 (one atom of rounding to the pot) and her 50,000,000 shares are burnt.
    let v = run("exit-net-entry");
    assert_eq!(transfers(&v, 4), vec![t("ex.ex.18.1", "ex.alice.16.0", 1, "49999999"), t("ex.ex.18.1", "ex.alice.16.0", 2, "5000000000"), t("ex.ex.21.1", "ex.ex.0.0", 3, "50000000")]);
    assert_eq!(figures(5, Faults::NONE), (111_000_000, 11_100_000_000, 111_000_000, 0, 0, 111_000_000));
}

/// REPORTED, NOT DECIDED (package A2, 2026-12-18): what rule 18's
/// arithmetic does to a leaver who joins a generation that an entry has
/// netted down to one share. The model follows the text; these are the
/// text's figures, typed, so that a change of the rule shows here.
/// `QS` = 10,000,000 * 2^32 stands for ONE waiting share when bob joins
/// with 2,000,000: his stake is 2,000,000 * 10,000,000 * 2^32 units, and
/// one step of `qacc` is worth stake / 2^64 = 4,656.6 atoms to him. A
/// slice of a minute pays 3,541 base (no step) and 354,100 quote (76).
#[test]
fn a_late_joiner_is_paid_in_steps_of_the_accumulator() {
    let m = state("exit-queue-late-joiner", 6);
    let bob = &m.s2.exits[&("bob".to_string(), 1)];
    assert_eq!(bob.stake, 2_000_000u128 * 10_000_000 * (1u128 << 32));
    assert_eq!(bob.stake >> 64, 4656);
    // Twenty slices later 70,809 shares of the queue are retired...
    let m = state("exit-queue-late-joiner", 26);
    assert_eq!(m.s2.markets[&1].queue.retired, 70_809);
    // ...and bob may claim no base at all for them, and 7,064,081 quote of about 7,080,800.
    assert_eq!(m.s2.exit_figures("bob", 1), Some((1_929_191, [0, 7_064_081])));
    // What nobody could claim ends in the fee pot when the generation's last row goes.
    let m = state("exit-queue-late-joiner", 29);
    assert_eq!((m.markets[&1].fx, m.markets[&1].fy), (70_810, 16_816));
    // Units that do not fit are refused for the block they do not fit in.
    let v = run("exit-queue-overflow");
    assert_eq!(refused(&v, 4), "overflow");
    assert!(v["steps"][5]["expect"]["refused"].is_null());
}

/// Rule 20, typed: BORROW (4) needs BAND (2), COVER (8) and QUEUE (32);
/// what this build has is MARGIN | BAND | QUEUE = 35.
#[test]
fn the_parts_this_build_has() {
    let mut m = state("clock-average", 1);
    let open = |bits| Action::Two(ex_model::stage2::Action2::SetOpen { bits });
    assert_eq!(m.s2.built, 35);
    assert_eq!(m.step(2000, "ex", &open(4)).unwrap_err(), "not built");
    assert_eq!(m.step(2000, "bob", &open(1)).unwrap_err(), "not owner");
    // With every part built (a later build): BORROW without QUEUE is refused...
    m.s2.built = 1023;
    assert_eq!(m.step(2000, "ex", &open(2 | 4 | 8)).unwrap_err(), "missing part");
    assert!(m.step(2000, "ex", &open(2 | 4 | 8 | 32)).is_ok());
    // ...unless the fault of the family is planted.
    m.faults = Faults::one(Fault::BorrowOpensWithoutQueue);
    assert!(m.step(2000, "ex", &open(2 | 4 | 8)).is_ok());
}
