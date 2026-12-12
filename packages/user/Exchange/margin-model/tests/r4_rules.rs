//! Rules revision 4, rule by rule: one named test for each thing the
//! specification says (stages 1 to 4). Numbers go to findings/r4-rules.txt.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const DAVE: Acct = 3;
const MAL: Acct = 4;
const NAMES: [&str; 5] = ["lp", "alice", "bob", "dave", "mallory"];
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn note(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let all: String = o.iter().map(|x| x.1.clone() + "\n").collect();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-rules.txt"), all).unwrap();
}
fn market(p: Params) -> Market {
    Market::genesis(p, &NAMES, &[[100_000_000_000; 2]; 5], LP, 100_000_000, 100_000_000)
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
fn refused(m: &Market, a: Action) -> Option<&'static str> {
    let mut c = m.clone();
    c.apply(&a).err().map(|e| e.0)
}
/// The lowest ratio level at which `acct` can borrow `amount` now.
fn lowest(m: &Market, acct: Acct, d: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(d).unwrap();
    while refused(m, Action::Borrow { acct, debt: d, amount, level }).is_some() {
        level += m.p.ratio_stride;
        assert!(level < m.p.ticks);
    }
    level
}
fn debt_of(m: &Market, d: usize, a: Acct) -> u64 {
    m.debt[d].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[d].sd, m.debt[d].shares)))
}
fn batches(m: &Market) -> Vec<Batch> {
    m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect()
}
fn bid(m: &Market, pct_below: i32) -> i32 {
    // a placeable bid about `pct_below` percent under the relay's price
    let spot = m.spot_tick();
    let mut t = spot;
    let target = m.price(spot) * (100 - pct_below as u128) / 100;
    while m.price(t) > target {
        t -= 1;
    }
    m.grid_snap(QUOTE, t)
}

/// Alice owes 20M at her lowest level; dave rests a lendable bid of 30M 5%
/// under the price; bob then borrows 15M far above. Returns the market and dave's tick.
fn alice_on_daves_bid(lend: bool) -> (Market, i32, Vec<Batch>) {
    let mut m = market(Params::default());
    let la = lowest(&m, ALICE, QUOTE, 20_000_000);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 20_000_000, level: la });
    let t = bid(&m, 5);
    run(&mut m, if lend { Action::PostLend { acct: DAVE, hold: QUOTE, tick: t, amount: 30_000_000 } } else { Action::Post { acct: DAVE, hold: QUOTE, tick: t, amount: 30_000_000 } });
    let lb = lowest(&m, BOB, QUOTE, 15_000_000) + 40;
    run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 15_000_000, level: lb });
    let b = batches(&m);
    (m, t, b)
}

#[test]
fn s1_lending_is_opt_in_and_a_cancel_is_free_or_refused() {
    let mut out = String::from("STAGE 1. THE LENDER LOCK. Relay 100,000,000 / 100,000,000. Alice owes 20,000,000 quote at the lowest level she is admitted at; dave rests a bid of 30,000,000 quote 5% under the price; bob then borrows 15,000,000 quote far above.\n");
    // Not lendable: the order is counted nowhere, so bob's borrow puts alice past the edge and she is covered.
    let (m, t, b) = alice_on_daves_bid(false);
    assert!(!b.is_empty(), "an order that is not lendable backs nobody");
    writeln!(out, "  Dave's bid NOT lendable: it is counted nowhere. Bob's borrow puts alice past the edge: {} of her debt is covered ({:.1}% of her level, minimum cover) for {} base, at her own cost; nothing is charged to bob. Dave's cancel: {}.", b[0].bought, b[0].partial_ppm as f64 / 1e4, b[0].sold, refused(&m, Action::Cancel { acct: DAVE, hold: QUOTE, tick: t }).unwrap_or("accepted")).unwrap();
    assert!(refused(&m, Action::Cancel { acct: DAVE, hold: QUOTE, tick: t }).is_none());
    // Lendable: alice stands on it, and dave is locked.
    let (mut m, t, b) = alice_on_daves_bid(true);
    assert!(b.is_empty(), "a lendable order inside alice's line keeps her inside the edge");
    let why = refused(&m, Action::Cancel { acct: DAVE, hold: QUOTE, tick: t });
    assert_eq!(why, Some(LOCKED));
    let e = m.r4_edge(QUOTE);
    writeln!(out, "  Dave's bid LENDABLE: nobody is covered. The edge: {} of the debt stands on orders, {} on the relay's curve. Dave's cancel is REFUSED ({}); nothing is charged, his wallet and order are as they were.", e.order_depth, e.relay_depth, why.unwrap()).unwrap();
    // Moving: toward the market always, away only if the lock allows.
    let toward = t + m.p.ratio_stride.max(1);
    let toward = (toward..toward + 40).find(|x| m.grid_ok(*x)).unwrap();
    assert!(refused(&m, Action::Move { acct: DAVE, hold: QUOTE, from: t, to: toward }).is_none(), "toward the market is always allowed");
    let far = bid(&m, 60);
    assert_eq!(refused(&m, Action::Move { acct: DAVE, hold: QUOTE, from: t, to: far }), Some(LOCKED_MOVE));
    writeln!(out, "  Moving it toward the market (tick {t} to {toward}): accepted. Moving it 60% under the price (beyond alice's line): REFUSED.").unwrap();
    // Interest: dave is paid while inside the edge; an order beyond it earns nothing.
    run(&mut m, Action::PostLend { acct: MAL, hold: QUOTE, tick: far, amount: 10_000_000 });
    run(&mut m, Action::NewBlock { dt: 86_400 });
    run(&mut m, Action::Poke { acct: LP });
    let (dave, mal) = (m.claims[DAVE][QUOTE] >> FP, m.claims[MAL][QUOTE] >> FP);
    let eq = m.equity_interest[QUOTE] >> FP;
    writeln!(out, "  One day of interest on 35,000,000 at 5%: dave (inside the edge) is credited {dave}; mallory's lendable bid 60% under the price (beyond the edge) {mal}; relay equity {eq} (its 25% and the relay's own lending).").unwrap();
    assert!(dave > 0 && mal == 0);
    // What frees dave: the debt going away.
    let w = m.wallet[DAVE];
    run(&mut m, Action::Repay { acct: BOB, debt: QUOTE, ppm: 1_000_000 });
    run(&mut m, Action::Cancel { acct: DAVE, hold: QUOTE, tick: t });
    assert_eq!(m.wallet[DAVE][QUOTE] - w[QUOTE], 30_000_000);
    assert_eq!(m.wallet[DAVE][BASE], w[BASE]);
    writeln!(out, "  After bob repays, dave's cancel is accepted and returns exactly 30,000,000 quote: nothing charged, nothing filled.").unwrap();
    note(10, out);
}

#[test]
fn s1_own_orders_do_not_back_own_debt() {
    // B1 of review r3: rest an order, borrow against it, pull it.
    let (mut m, t, _) = alice_on_daves_bid(true);
    // Alice now rests her own lendable bid above dave's and dave tries to leave: her order does not back her.
    let ta = (t + 1..t + 60).find(|x| m.grid_ok(*x)).unwrap();
    run(&mut m, Action::PostLend { acct: ALICE, hold: QUOTE, tick: ta, amount: 30_000_000 });
    assert_eq!(refused(&m, Action::Cancel { acct: DAVE, hold: QUOTE, tick: t }), Some(LOCKED), "alice's own order does not free dave");
    assert!(refused(&m, Action::Cancel { acct: ALICE, hold: QUOTE, tick: ta }).is_none(), "her own order backs nobody else here, so she may pull it");
    assert_eq!(m.claims[ALICE][QUOTE], 0);
    note(11, "  Own orders: alice's own lendable bid of 30,000,000 above dave's does not back her debt (dave stays locked) and earns nothing on it; she may cancel it.\n".into());
}

#[test]
fn s2_a_full_level_takes_no_new_debt() {
    let mut out = String::from("STAGE 2. LEVEL CAPACITY beside the debt limit. Capacity of a level at ratio m over the relay's price: (m - 1) / (2m) of the relay's reserve of the debt token.\n  | ratio level | m | capacity | creation bound alone admits | debt limit (0.5) |\n  |---|---|---|---|---|\n");
    let m0 = market(Params::default());
    let base = m0.min_creation_level(QUOTE).unwrap();
    for up in [4, 10, 20, 40, 80, 120] {
        let level = base + up;
        // the most one borrower can take at this level, by bisection, with and without the cap
        let most = |p: Params| {
            let m = market(p);
            let (mut lo, mut hi) = (0u64, 99_000_000u64);
            while lo + 10_000 < hi {
                let mid = (lo + hi) / 2;
                if refused(&m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: mid, level }).is_none() { lo = mid } else { hi = mid }
            }
            lo
        };
        let with = most(Params::default());
        let without = most(Params { level_cap_ppm: 0, debt_limit_ppm: 0, ..Params::default() });
        let ratio = m0.rprice(level) as f64 / PRICE_ONE as f64;
        writeln!(out, "  | {level} | {ratio:.3} | {with} | {without} | 50000000 |").unwrap();
        assert!(with <= without);
    }
    // A full level refuses; the next level up takes it.
    let mut m = market(Params::default());
    let level = base + 10;
    let cap_amount = {
        let (mut lo, mut hi) = (0u64, 99_000_000u64);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if refused(&m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: mid, level }).is_none() { lo = mid } else { hi = mid }
        }
        lo
    };
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: cap_amount, level });
    let why = refused(&m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 100_000, level });
    let higher = lowest(&m, BOB, QUOTE, 100_000);
    writeln!(out, "  Alice fills level {level} with {cap_amount}. Bob's 100,000 at the same level: {}. The lowest level that takes it: {higher}. Nobody is covered for the cap alone.", why.unwrap_or("accepted")).unwrap();
    assert!(why.is_some() && higher > level);
    note(20, out);
}

#[test]
fn s3_a_trade_does_not_trigger_a_cover_by_moving_spot() {
    let mut out = String::from("STAGE 3. THE TRIGGER BY DEPTH, the relay's part at the average.\n");
    let mut m = market(Params::default());
    let la = lowest(&m, ALICE, QUOTE, 20_000_000);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 20_000_000, level: la });
    // Mallory sells base as hard as she can: the relay stops at its speed limit and nobody is covered.
    let mut c = m.clone();
    run(&mut c, Action::Trade { acct: MAL, sell: BASE, amount: 50_000_000, min_out: 0 });
    let stopped = c.events.iter().find_map(|e| if let Event::Trade { stopped, amount, .. } = e { Some((*stopped, *amount)) } else { None }).unwrap();
    assert!(batches(&c).is_empty());
    writeln!(out, "  Alice owes 20,000,000 at her lowest level, no orders. Mallory sells 50,000,000 base: {} of it trades, the relay stops at its speed limit (price {:.4}), {} is left unfilled; NOBODY is covered. Under rules r3 this trade stopped at alice's level or made mallory the displacer.", stopped.1, c.res[1] as f64 / c.res[0] as f64, stopped.0).unwrap();
    // Held: the average follows and the cover comes by minimum cover.
    let mut covered = 0u64;
    let mut n = 0;
    let mut first = None;
    for i in 0..48 {
        run(&mut c, Action::NewBlock { dt: 300 });
        let _ = c.apply(&Action::Trade { acct: MAL, sell: BASE, amount: 5_000_000, min_out: 0 });
        for b in batches(&c) {
            covered += b.bought;
            n += 1;
            first.get_or_insert((i + 1) * 300);
        }
    }
    writeln!(out, "  She keeps selling to the limit every 300 s for 4 hours: the average follows, and alice is covered by minimum cover as her line is reached: first after {} s, {n} covers, {covered} of her 20,000,000 in all; price now {:.4}; she still owes {}.", first.unwrap_or(0), c.res[1] as f64 / c.res[0] as f64, debt_of(&c, QUOTE, ALICE)).unwrap();
    assert!(n > 0, "a held move does cover");
    note(30, out);
}

#[test]
fn s3_minimum_cover_keeps_the_exact_ratio() {
    let mut out = String::new();
    let mut m = market(Params::default());
    let la = lowest(&m, ALICE, QUOTE, 20_000_000);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 20_000_000, level: la });
    let r0 = m.ratio_of(QUOTE, la);
    let c0 = m.debt[QUOTE].levels[&la].locked;
    // The owner's small order at the edge: bob borrows a little above her.
    let lb = lowest(&m, BOB, QUOTE, 2_000_000) + 40;
    run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 2_000_000, level: lb });
    let b = batches(&m);
    assert_eq!(b.len(), 1);
    let r1 = m.ratio_of(QUOTE, la);
    assert!(b[0].partial_ppm > 0 && r1 > r0 && m.debt[QUOTE].pos[ALICE].unwrap().level == la);
    writeln!(out, "  MINIMUM COVER, exact ratio. Alice owes 20,000,000 at level {la} (collateral {c0}). Bob borrows 2,000,000 above her. Her level is covered by {:.3}%: {} of debt for {} base (penalty {} to relay equity). What is left stays at level {la} with its ratio raised from {:.6} to {:.6} base per quote, exact (not rounded to the 2% ratio grid): she owes {} on {} of collateral. Under rules r3 the same small action could not be made at all at the edge (the remainder was rounded down to the grid).", b[0].partial_ppm as f64 / 1e4, b[0].bought, b[0].sold, b[0].levels[0].penalty, r0 as f64 / PRICE_ONE as f64, r1 as f64 / PRICE_ONE as f64, debt_of(&m, QUOTE, ALICE), m.debt[QUOTE].levels[&la].locked).unwrap();
    // Whole-level fallback for comparison.
    let mut w = market(Params { min_cover: false, ..Params::default() });
    run(&mut w, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 20_000_000, level: la });
    run(&mut w, Action::Borrow { acct: BOB, debt: QUOTE, amount: 2_000_000, level: lb });
    let bw = batches(&w);
    writeln!(out, "  The fallback (whole level, setting r4-whole-level) covers all {} for {} base on the same action.", bw[0].bought, bw[0].sold).unwrap();
    assert!(bw[0].bought > 19_000_000);
    note(31, out);
}

#[test]
fn s3_being_covered_is_never_better_than_closing() {
    // Alice is about to be covered whole. Closing herself: buy the debt token in the market, repay.
    let mut out = String::new();
    for (label, pen) in [("penalty 0.1% (default)", 1_000u64), ("no penalty", 0)] {
        let mut m = market(Params { penalty_ppm: pen, min_cover: false, ..Params::default() });
        let la = lowest(&m, ALICE, QUOTE, 5_000_000);
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 5_000_000, level: la });
        let worth = |m: &Market| m.wallet[ALICE][0] as i128 + m.wallet[ALICE][1] as i128 + m.debt[QUOTE].pos[ALICE].map_or(0, |p| m.locked_at(QUOTE, p.units, p.level) as i128) - debt_of(m, QUOTE, ALICE) as i128;
        let w0 = worth(&m);
        // covered
        let mut c = m.clone();
        c.force_cover_all();
        let covered = worth(&c) - w0;
        // closing: she holds the borrowed quote already, so closing costs her nothing but dust; the fair comparison is a borrower who has SPENT the loan: buy it back, then repay.
        let mut s = m.clone();
        // The same purchase as her own taker order at the base fee: the speed limit and the surcharge set aside (a cover is exempt from both).
        s.p.speed_ppm = 0;
        s.p.dir.cap_ppm = s.p.taker_fee_ppm;
        s.wallet[ALICE][QUOTE] -= 5_000_000;
        s.supply[QUOTE] -= 5_000_000;
        let w1 = worth(&s);
        let (mut lo, mut hi) = (5_000_000u64, 7_000_000u64);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            let mut t = s.clone();
            t.apply(&Action::Trade { acct: ALICE, sell: BASE, amount: mid, min_out: 0 }).unwrap();
            if t.wallet[ALICE][QUOTE] >= s.wallet[ALICE][QUOTE] + debt_of(&s, QUOTE, ALICE) { hi = mid } else { lo = mid }
        }
        run(&mut s, Action::Trade { acct: ALICE, sell: BASE, amount: hi, min_out: 0 });
        run(&mut s, Action::Repay { acct: ALICE, debt: QUOTE, ppm: 1_000_000 });
        let closing = worth(&s) - w1;
        writeln!(out, "  PENALTY, {label}: alice owes 5,000,000 and has spent the loan. Being covered whole costs her {} (slippage, the taker fee, the penalty); buying the quote back herself at the base fee and repaying costs her {}. (With the speed limit on she cannot buy it back in one order at all: 5% of the pool is past the limit. A cover is exempt.)", -covered, -closing).unwrap();
        if pen > 0 {
            assert!(covered <= closing, "being covered must not be better than closing");
        }
    }
    note(32, out);
}

#[test]
fn s4_the_relays_discipline() {
    let mut out = String::from("STAGE 4. THE RELAY'S DISCIPLINE.\n");
    let p = Params::default();
    let m = market(p.clone());
    // Speed limit.
    let mut c = m.clone();
    run(&mut c, Action::Trade { acct: MAL, sell: QUOTE, amount: 30_000_000, min_out: 0 });
    let (used, stopped, fee, sur) = c.events.iter().find_map(|e| if let Event::Trade { amount, stopped, fee, surcharge, .. } = e { Some((*amount, *stopped, *fee, *surcharge)) } else { None }).unwrap();
    let px = c.res[1] as f64 / c.res[0] as f64;
    writeln!(out, "  SPEED LIMIT ({}% from the slow average): a purchase with 30,000,000 quote trades {used} and leaves {stopped} unfilled; the relay's price stops at {px:.4}. Fees {fee}, of which surcharge {sur}.", p.speed_ppm as f64 / 1e4).unwrap();
    assert!(px < 1.0 + 1.5 * p.speed_ppm as f64 / 1e6 && stopped > 0);
    // Resting orders beyond the limit still fill.
    let mut d = m.clone();
    let ask = (d.spot_tick() + 1..d.spot_tick() + 400).find(|t| d.grid_ok(*t) && d.price(*t) > PRICE_ONE * 105 / 100).unwrap();
    run(&mut d, Action::Post { acct: DAVE, hold: BASE, tick: ask, amount: 5_000_000 });
    run(&mut d, Action::Trade { acct: MAL, sell: QUOTE, amount: 30_000_000, min_out: 0 });
    let bo = d.events.iter().find_map(|e| if let Event::Trade { book_out, .. } = e { Some(*book_out) } else { None }).unwrap();
    writeln!(out, "  The same with dave's ask of 5,000,000 base resting 5% above the price: the relay stops at its limit and the order beyond it fills ({bo} base from the book).").unwrap();
    assert!(bo > 0);
    // No free leg: the way back pays the base fee.
    let got = c.wallet[MAL][BASE] - m.wallet[MAL][BASE];
    let mut back = c.clone();
    run(&mut back, Action::Trade { acct: MAL, sell: BASE, amount: got, min_out: 0 });
    let (bfee, bsur) = back.events.iter().find_map(|e| if let Event::Trade { fee, surcharge, .. } = e { Some((*fee, *surcharge)) } else { None }).unwrap();
    writeln!(out, "  NO FREE LEG: selling the {got} base straight back (toward the average) pays the base fee: {bfee} ({:.3}% of the trade), surcharge {bsur}. The round trip costs mallory {}.", bfee as f64 * 100.0 / got as f64, (m.wallet[MAL][0] + m.wallet[MAL][1]) as i128 - (back.wallet[MAL][0] + back.wallet[MAL][1]) as i128).unwrap();
    assert!(bfee > 0 && bsur == 0);
    // No chase: after a cover the reversal side stays at the price before it.
    let mut n = market(Params { min_cover: false, ..p.clone() });
    let la = lowest(&n, ALICE, QUOTE, 20_000_000);
    run(&mut n, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 20_000_000, level: la });
    let before = n.res[1] as f64 / n.res[0] as f64;
    n.force_cover_all();
    let after = n.res[1] as f64 / n.res[0] as f64;
    writeln!(out, "  NO CHASE: alice's 20,000,000 is covered whole; the relay's price goes from {before:.4} to {after:.4}. A buyer of base right after (the reversal):").unwrap();
    for (label, dt) in [("at once", 0u64), ("after 900 s", 900), ("after 1800 s", 1800), ("after 3600 s (the window)", 3600)] {
        let mut t = n.clone();
        if dt > 0 {
            t.apply(&Action::NewBlock { dt }).unwrap();
        }
        let w = t.wallet[MAL];
        if t.apply(&Action::Trade { acct: MAL, sell: QUOTE, amount: 1_000_000, min_out: 0 }).is_err() {
            writeln!(out, "    {label}: refused").unwrap();
            continue;
        }
        let paid = w[1] - t.wallet[MAL][1];
        let got = t.wallet[MAL][0] - w[0];
        let nc = sum_surcharge(&t);
        writeln!(out, "    {label}: pays {:.4} quote per base for {got} base (the curve alone would give it at about {:.4}); {nc} of the {paid} paid goes to relay equity above the base fee.", paid as f64 / got as f64, t.res[1] as f64 / t.res[0] as f64).unwrap();
        if dt == 0 {
            assert!(paid as f64 / got as f64 > before * 0.99, "the reversal pays the price before the cover");
        }
    }
    note(40, out);
}
fn sum_surcharge(m: &Market) -> u64 {
    m.events.iter().map(|e| if let Event::Trade { surcharge, .. } = e { *surcharge } else { 0 }).sum()
}

/// [approved], shown wrong: "the relay's part valued at the average,
/// never at spot": a cover moves the real relay and not the average, so
/// the next level is valued against reserves the relay no longer has.
#[test]
fn s3_the_trigger_at_the_average_as_written_leaves_a_shortfall() {
    let run_with = |t: TriggerRef| -> (u64, u64, u64) {
        let mut m = market(Params { trigger_ref: t, ..Params::default() });
        let l = lowest(&m, ALICE, QUOTE, 10_000_000);
        // three longs on neighbouring levels, the safest first; no orders
        for (a, up) in [(DAVE, 8), (BOB, 4), (ALICE, 0)] {
            let level = (l + up..l + 200).step_by(2).find(|lv| refused(&m, Action::Borrow { acct: a, debt: QUOTE, amount: 10_000_000, level: *lv }).is_none()).unwrap();
            run(&mut m, Action::Borrow { acct: a, debt: QUOTE, amount: 10_000_000, level });
        }
        // five quiet years, one action a year: interest carries the levels to the edge
        let (mut short, mut n, mut debt) = (0u64, 0u64, 0u64);
        for _ in 0..5 {
            m.apply(&Action::NewBlock { dt: 365 * 86_400 }).unwrap();
            m.apply(&Action::Poke { acct: LP }).unwrap();
            short += m.events.iter().map(|e| if let Event::Loss { amount, .. } = e { *amount } else { 0 }).sum::<u64>();
            let b = batches(&m);
            n += b.len() as u64;
            debt += b.iter().map(|b| b.bought).sum::<u64>();
        }
        (short, n, debt)
    };
    let (written, fixed, worse) = (run_with(TriggerRef::Average), run_with(TriggerRef::AverageWithCovers), run_with(TriggerRef::WorseOfSpotAndAverage));
    note(33, format!("  THE TRIGGER AT THE AVERAGE AS WRITTEN (setting r4-trigger-average): three longs of 10,000,000 on neighbouring levels, no orders, five quiet years, one action a year. As written: {} covers, {} of debt, and {} of collateral SHORT (relay equity's loss): each cover takes quote out of the real relay, the average does not move, and the next level is held against a relay that is no longer there. With a cover carrying the average with it (the model's default): {} covers, {} of debt, short {}. With the relay valued at the worse of spot and average: {} covers, short {}.\n", written.1, written.2, written.0, fixed.1, fixed.2, fixed.0, worse.1, worse.0));
    assert!(written.0 > 0, "the trigger at the average as written should leave a shortfall here");
    assert_eq!((fixed.0, worse.0), (0, 0));
}
