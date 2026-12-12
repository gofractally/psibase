//! Partial liquidation by MINIMUM COVER (switch `partial_cover`, off by
//! default; the owner's direction, not decided). The owner's two examples
//! as tests, and the measurements asked for: push-and-trade-back below and
//! above cascade size, a level made cascade-size by others joining it,
//! repeated small covers, and a level worn down block by block by interest.
//! Everything measured is written to findings/partial.txt.
use exchange_margin_model::check::{apply_checked, Depth};
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const MALLORY: Acct = 3;
const M2: Acct = 4;
const START: u64 = 4_000_000_000;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn say(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("partial.txt"), o.iter().map(|(_, t)| format!("{t}\n")).collect::<String>()).unwrap();
}
fn market(p: Params, pool: u64) -> Market {
    Market::genesis(p, &["lp", "alice", "bob", "mallory", "mallory2"], &[[START; 2]; 5], LP, pool, pool)
}
fn partial(fee: u64, pay: PartialPay) -> Params {
    Params { partial_cover: true, partial_pay: pay, taker_fee_ppm: fee, min_order: 1, min_borrow: 1, ..Params::default() }
}
/// Apply with S1 to S4 checked; panics on any violation beyond dust.
fn run(m: &mut Market, a: Action) -> bool {
    let f = apply_checked(m, &a, Depth::Solvency);
    assert!(f.hard.is_none(), "{a}: {:?}", f.hard);
    for (n, d) in &f.soft {
        assert!(!(n.starts_with("S2-") || n.starts_with("S3-") || *n == "S4-equity-not-redeemable"), "{a}: {n}: {d}");
    }
    f.refused.is_none()
}
fn lowest(m: &Market, acct: Acct, debt: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(debt).unwrap();
    while m.clone().apply(&Action::Borrow { acct, debt, amount, level }).is_err() {
        level += m.p.ratio_stride;
    }
    level
}
fn debt_of(m: &Market, a: Acct) -> u64 {
    m.debt[QUOTE].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[QUOTE].sd, m.debt[QUOTE].shares)))
}
/// Per token: wallet, collateral less debt, against the start.
fn worth(m: &Market, a: Acct) -> i64 {
    let mut w = m.wallet[a][0] as i64 + m.wallet[a][1] as i64 - 2 * START as i64;
    if let Some(p) = m.debt[QUOTE].pos[a] {
        w += m.locked_for(p.units, p.level) as i64 - debt_of(m, a) as i64;
    }
    w
}
fn batches(m: &Market) -> Vec<Batch> {
    m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect()
}
/// A long at the lowest admissible level, and the price walked down to
/// the very edge of its level by an order with no limit (it stops there).
fn at_the_edge(p: Params, pool: u64, debt: u64) -> (Market, i32) {
    let mut m = market(p, pool);
    let level = lowest(&m, ALICE, QUOTE, debt);
    assert!(run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: debt, level }));
    assert!(run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: pool / 2, min_out: 0 }));
    assert!(batches(&m).is_empty() && debt_of(&m, ALICE) == debt);
    (m, level)
}

/// The owner: "A $1 order shouldn't force cover a $1000 order." 100 atoms
/// to the dollar: alice owes 100,000; the order is 100.
#[test]
fn a_one_dollar_order_does_not_force_cover_a_thousand_dollar_position() {
    for (name, on) in [("minimum cover ON", true), ("whole liquidation (default)", false)] {
        let (mut m, level) = at_the_edge(Params { partial_cover: on, ..partial(1_000, PartialPay::TriggerPrice) }, 1_000_000, 100_000);
        let traded = run(&mut m, Action::Trade { acct: BOB, sell: BASE, amount: 100, min_out: 1 });
        let b = batches(&m);
        let (covered, sold, paid): (u64, u64, u64) = (b.iter().map(|x| x.bought).sum(), b.iter().map(|x| x.sold).sum(), b.iter().map(|x| x.displacer_paid).sum());
        let stopped = m.events.iter().find_map(|e| if let Event::Trade { stopped, .. } = e { Some(*stopped) } else { None });
        say(10, format!("OWNER EXAMPLE 1, {name}: alice owes 100,000 ($1,000) at ratio level {level}, the price stands at the edge of her level, bob sells 100 base ($1) with a limit. Order {}; debt covered {covered} of 100,000 ({} base of her collateral sold; bob paid {paid} for the crossing); alice still owes {}; of bob's order {:?} did not trade.", if traded { "accepted" } else { "refused" }, sold, debt_of(&m, ALICE), stopped));
        if on {
            assert!(debt_of(&m, ALICE) > 99_000, "a $1 order covered more than 1% of a $1,000 position");
            assert!(sold <= 100, "the cover is no more than the order's volume");
        }
    }
}

/// The owner: "a matching $10k order shouldn't have to cover more if $2000
/// liquidated would have improved the debt/margin position enough."
#[test]
fn a_matching_ten_thousand_dollar_order_covers_only_what_is_needed() {
    for (name, on, pay) in [("minimum cover ON, covered pay the trigger price", true, PartialPay::TriggerPrice), ("minimum cover ON, covered pay the curve price", true, PartialPay::CurvePrice), ("whole liquidation (default)", false, PartialPay::TriggerPrice)] {
        let (mut m, level) = at_the_edge(Params { partial_cover: on, ..partial(1_000, pay) }, 20_000_000, 1_000_000);
        let before = worth(&m, ALICE);
        let traded = run(&mut m, Action::Trade { acct: BOB, sell: BASE, amount: 1_000_000, min_out: 1 });
        let b = batches(&m);
        let covered: u64 = b.iter().map(|x| x.bought).sum();
        let paid: u64 = b.iter().map(|x| x.displacer_paid).sum();
        let cascade = b.iter().filter(|x| x.cause == "cascade").map(|x| x.bought).sum::<u64>();
        let to = m.debt[QUOTE].pos[ALICE].map(|p| p.level);
        let stopped = m.events.iter().find_map(|e| if let Event::Trade { stopped, .. } = e { Some(*stopped) } else { None });
        say(11, format!("OWNER EXAMPLE 2, {name}: pool $200,000 a side; alice owes 1,000,000 ($10,000) at ratio level {level}, the price at the edge of her level; bob sells 1,000,000 base ($10,000) with a limit. Order {}; debt covered {covered} (${:.0}) of 1,000,000, of which {cascade} as cascade at her own cost; bob paid {paid} for the crossing; alice still owes {} and sits at ratio level {:?}; her worth at 1:1 changed by {:+}; of bob's order {:?} did not trade.", if traded { "accepted" } else { "refused" }, covered as f64 / 100.0, debt_of(&m, ALICE), to, worth(&m, ALICE) - before, stopped));
        if on {
            assert!(traded && covered > 0 && covered < 1_000_000, "the matching order must cover a part, not the whole");
        }
    }
}

/// Wallets, and collateral less debt, valued at 1 quote per base, against the start.
fn all_closed_gain(m: &Market, a: Acct) -> i64 {
    worth(m, a)
}
/// Borrow for alice (and for a joiner on her level), then mallory pushes
/// the price down with a limit order of `push` and trades the quote back.
/// Returns (mallory's gain, alice's change, the joiner's change, debt
/// covered on the taker's side, as cascade, alice's debt left), at 1:1.
fn push_and_back(p: Params, pool: u64, alice_debt: u64, joiner_debt: u64, push: u64) -> (i64, i64, i64, u64, u64, u64) {
    let mut m = market(p, pool);
    // The level is the lowest that admits all of the debt at once.
    let level = lowest(&m, ALICE, QUOTE, alice_debt + joiner_debt);
    assert!(run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: alice_debt, level }));
    if joiner_debt > 0 {
        assert!(run(&mut m, Action::Borrow { acct: M2, debt: QUOTE, amount: joiner_debt, level }));
        assert!(batches(&m).is_empty());
    }
    let q0 = m.wallet[MALLORY][QUOTE];
    let ok = run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: push, min_out: 1 });
    let b = if ok { batches(&m) } else { vec![] };
    let taker_side: u64 = b.iter().filter(|x| x.cause == "trade").map(|x| x.bought).sum();
    let cascade: u64 = b.iter().filter(|x| x.cause == "cascade").map(|x| x.bought).sum();
    let got = m.wallet[MALLORY][QUOTE] - q0;
    if got > 0 {
        run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
    }
    // Buy back, at the price now, the quote the covers took out of the relay.
    let back = taker_side + cascade;
    if back > 0 {
        run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: back, min_out: 0 });
    }
    (all_closed_gain(&m, MALLORY), worth(&m, ALICE), worth(&m, M2), taker_side, cascade, debt_of(&m, ALICE))
}

/// Push-and-trade-back against a level below and above cascade size, by
/// level size, fee and who pays; whole liquidation beside it.
#[test]
fn push_and_trade_back_by_level_size() {
    let mut t = String::from("PUSH AND TRADE BACK (review r3 C3) by level size. Pool 1,000,000 a side; alice alone at the lowest level the creation bound admits; mallory sells 400,000 base with a limit, then trades back. Gains at 1 quote per base.\n");
    writeln!(t, "{:>6} {:>5} {:<34} | {:>10} {:>10} | {:>11} {:>9} {:>10}", "level", "fee", "liquidation", "mallory", "alice", "taker side", "cascade", "debt left").unwrap();
    for pct in [2u64, 5, 8, 12, 16, 20] {
        for fee in [0u64, 1_000] {
            for (name, p) in [
                ("minimum cover, trigger price", partial(fee, PartialPay::TriggerPrice)),
                ("minimum cover, curve price", partial(fee, PartialPay::CurvePrice)),
                ("whole, spot at the level (default)", Params { partial_cover: false, ..partial(fee, PartialPay::TriggerPrice) }),
                ("whole, spot at the trade's start", Params { partial_cover: false, trade_spot: TradeSpot::AtStart, ..partial(fee, PartialPay::TriggerPrice) }),
            ] {
                let (mal, alice, _, side, cascade, left) = push_and_back(p, 1_000_000, pct * 10_000, 0, 400_000);
                writeln!(t, "{:>5}% {:>4}% {:<34} | {:>+10} {:>+10} | {:>11} {:>9} {:>10}{}", pct, fee as f64 / 10_000.0, name, mal, alice, side, cascade, left, if mal > 0 { "  <-- GAIN" } else { "" }).unwrap();
            }
        }
    }
    // Pool depth: the same at ten times the size.
    let (mal, alice, _, side, cascade, left) = push_and_back(partial(1_000, PartialPay::TriggerPrice), 10_000_000, 1_200_000, 0, 4_000_000);
    writeln!(t, "pool ten times deeper, level 12%, fee 0.1%, minimum cover at the trigger price: mallory {mal:+}, alice {alice:+}, taker side {side}, cascade {cascade}, debt left {left} (the figures scale with the pool)").unwrap();
    say(20, t);
}

/// Can an account be made cascade-size by OTHERS joining its ratio level?
#[test]
fn others_joining_a_level_make_it_cascade_size() {
    let mut t = String::from("JOINING A LEVEL. Pool 1,000,000; alice owes 30,000 (3% of the pool) at the lowest level that admits 150,000 of debt; mallory's second account may join the SAME level with 120,000; mallory then pushes 400,000 base with a limit and trades back. At 1 quote per base.\n");
    for fee in [0u64, 1_000] {
        for (name, pay) in [("trigger price", PartialPay::TriggerPrice), ("curve price", PartialPay::CurvePrice)] {
            // The same level in both runs: fix it by borrowing the joiner's part and repaying it.
            let alone = {
                let mut m = market(partial(fee, pay), 1_000_000);
                let level = lowest(&m, ALICE, QUOTE, 150_000);
                run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 30_000, level });
                let q0 = m.wallet[MALLORY][QUOTE];
                run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 400_000, min_out: 1 });
                let b = batches(&m);
                let covered: u64 = b.iter().map(|x| x.bought).sum();
                let got = m.wallet[MALLORY][QUOTE] - q0;
                run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
                if covered > 0 {
                    run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: covered, min_out: 0 });
                }
                (worth(&m, MALLORY), worth(&m, ALICE), covered, debt_of(&m, ALICE))
            };
            let (mal, alice, joiner, side, cascade, left) = push_and_back(partial(fee, pay), 1_000_000, 30_000, 120_000, 400_000);
            writeln!(t, "fee {}%, {name}: alice ALONE on the level: mallory {:+}, alice {:+}, debt covered {}, alice still owes {}. With the joiner on her level: mallory {mal:+} and her joining account {joiner:+} (together {:+}), alice {alice:+}; covered on the taker's side {side}, as cascade {cascade}; alice still owes {left}.", fee as f64 / 10_000.0, alone.0, alone.1, alone.2, alone.3, mal + joiner).unwrap();
        }
    }
    say(30, t);
}

/// Repeated small pushes at a level standing at its bound, against one
/// whole liquidation.
#[test]
fn repeated_partial_covers_against_one_whole_liquidation() {
    let mut t = String::from("REPEATED PARTIAL COVERS. Pool 1,000,000; alice owes 100,000 and the price stands at the edge of her level. Mallory sells 20,000 base with a limit and buys back, 40 times (minimum cover), against ONE such push under whole liquidation. At 1 quote per base, from the edge.\n");
    for fee in [0u64, 1_000] {
        for (name, p, rounds) in [
            ("minimum cover, trigger price, 40 pushes", partial(fee, PartialPay::TriggerPrice), 40),
            ("minimum cover, curve price, 40 pushes", partial(fee, PartialPay::CurvePrice), 40),
            ("whole (spot at the level), 1 push", Params { partial_cover: false, ..partial(fee, PartialPay::TriggerPrice) }, 1),
            ("whole (spot at the start), 1 push", Params { partial_cover: false, trade_spot: TradeSpot::AtStart, ..partial(fee, PartialPay::TriggerPrice) }, 1),
        ] {
            let (mut m, _) = at_the_edge(p, 1_000_000, 100_000);
            let (a0, m0, eq0) = (worth(&m, ALICE), worth(&m, MALLORY), m.fees[0] + m.fees[1]);
            let (mut n_batches, mut covered) = (0, 0u64);
            for _ in 0..rounds {
                let q0 = m.wallet[MALLORY][QUOTE];
                if !run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 20_000, min_out: 1 }) {
                    break;
                }
                let b = batches(&m);
                n_batches += b.len();
                let c: u64 = b.iter().map(|x| x.bought).sum();
                covered += c;
                let got = m.wallet[MALLORY][QUOTE] - q0;
                run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: got + c, min_out: 0 });
            }
            writeln!(t, "fee {}%, {name}: {n_batches} batches, debt covered {covered}, alice still owes {}; alice {:+}, mallory {:+}, taker fees to relay equity {}", fee as f64 / 10_000.0, debt_of(&m, ALICE), worth(&m, ALICE) - a0, worth(&m, MALLORY) - m0, (m.fees[0] + m.fees[1] - eq0) >> FP).unwrap();
        }
    }
    say(40, t);
}

/// A level at its bound worn down block by block by interest.
#[test]
fn a_level_at_the_bound_is_covered_a_little_every_block() {
    let mut t = String::from("INTEREST AT THE BOUND. Pool 1,000,000; alice owes 100,000 at the lowest level; nothing trades; a block every 600 s for 30 days; the rate is held at the ceiling, 500% a year, so that interest reaches the bound within the month.\n");
    for (name, on) in [("minimum cover", true), ("whole liquidation (default)", false)] {
        let d = Params::default();
        let mut m = market(Params { partial_cover: on, rate_initial: d.rate_ceiling, rate_floor: d.rate_ceiling, ..partial(1_000, PartialPay::TriggerPrice) }, 1_000_000);
        let level = lowest(&m, ALICE, QUOTE, 100_000);
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level });
        let a0 = worth(&m, ALICE);
        let (mut blocks_with_cover, mut n, mut covered, mut sold, mut fees, mut first, mut smallest) = (0, 0, 0u64, 0u64, 0u64, 0, u64::MAX);
        for i in 0..4320 {
            run(&mut m, Action::NewBlock { dt: 600 });
            run(&mut m, Action::Poke { acct: LP });
            let b = batches(&m);
            if !b.is_empty() {
                blocks_with_cover += 1;
                if first == 0 {
                    first = i + 1;
                }
            }
            for x in &b {
                n += 1;
                covered += x.bought;
                sold += x.sold;
                fees += x.fee;
                smallest = smallest.min(x.bought);
            }
        }
        writeln!(t, "{name}: first cover at block {first}; {blocks_with_cover} of 4320 blocks had a cover ({n} batches: one batch, one level row and one or two fills a block); debt covered {covered} for {sold} base, smallest cover {} quote; taker fees on those covers {fees} base ({:.3}% of what was sold: the fee rounds up on every cover); alice still owes {} at ratio level {:?}; alice's worth at 1:1 changed by {:+}", if smallest == u64::MAX { 0 } else { smallest }, if sold > 0 { fees as f64 * 100.0 / sold as f64 } else { 0.0 }, debt_of(&m, ALICE), m.debt[QUOTE].pos[ALICE].map(|p| p.level), worth(&m, ALICE) - a0).unwrap();
    }
    say(50, t);
}
