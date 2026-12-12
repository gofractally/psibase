//! The directional fee (note section 13), settings A and B: the two named
//! tests of its mechanics, and what the fee is at a glance.
//!
//! - `splitting_an_order_changes_nothing`: one order against the same
//!   amount in 2, 10 and 100 pieces in one block.
//! - `one_gap_equals_many_single_steps`: the averages after one gap of n
//!   seconds against n single one-second blocks.
//!
//! What is measured is written to findings/dfee-mechanics.txt.
use exchange_margin_model::check::{apply_checked, Depth};
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const CAROL: Acct = 3;
const START: u64 = 1 << 39;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn say(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dfee-mechanics.txt"), o.iter().map(|(_, t)| format!("{t}\n")).collect::<String>()).unwrap();
}
fn params(mode: FeeMode) -> Params {
    Params { dir: DirFee { mode, ..DirFee::default() }, ..Params::default() }
}
fn market(p: Params, pool: u64) -> Market {
    Market::genesis(p, &["lp", "alice", "bob", "carol"], &[[START; 2]; 4], LP, pool, pool)
}
/// Apply with every check; panics on anything that must hold.
fn run(m: &mut Market, a: Action) -> bool {
    let f = apply_checked(m, &a, Depth::Solvency);
    assert!(f.hard.is_none(), "{a}: {:?}", f.hard);
    for (n, d) in &f.soft {
        assert!(!(n.starts_with("S2-") || n.starts_with("S3-") || *n == "S4-equity-not-redeemable"), "{a}: {n}: {d}");
    }
    f.refused.is_none()
}
fn block(m: &mut Market, dt: u64) {
    run(m, Action::NewBlock { dt });
    run(m, Action::Poke { acct: LP });
}
/// (fee, surcharge, out, relay in, book in) of the last trade.
fn trade_of(m: &Market) -> (u64, u64, u64, u64, u64) {
    m.events.iter().find_map(|e| if let Event::Trade { fee, surcharge, out, relay_in, book_in, .. } = e { Some((*fee, *surcharge, *out, *relay_in, *book_in)) } else { None }).expect("a trade")
}
fn price(m: &Market) -> f64 {
    m.res[1] as f64 / m.res[0] as f64
}
fn avg(v: i64) -> f64 {
    2f64.powf(v as f64 / 281474976710656.0)
}

/// A market whose price has moved up 6% and whose averages have only
/// partly followed: the slow one is below spot, the fast one between.
fn displaced(mode: FeeMode, pool: u64, book: bool) -> Market {
    let mut m = market(params(mode), pool);
    block(&mut m, 1);
    assert!(run(&mut m, Action::Trade { acct: CAROL, sell: QUOTE, amount: pool / 100 * 3, min_out: 0 }));
    block(&mut m, 200);
    if book {
        let t = m.spot_tick();
        for (i, off) in [1, 2, 4, 7].iter().enumerate() {
            assert!(run(&mut m, Action::Post { acct: ALICE, hold: BASE, tick: t + off, amount: pool / 200 * (i as u64 + 1) }));
            assert!(run(&mut m, Action::Post { acct: ALICE, hold: QUOTE, tick: t - off, amount: pool / 200 * (i as u64 + 1) }));
        }
    }
    m
}

/// NAMED TEST. One order against the same amount cut in 2, 10 and 100
/// pieces, all in one block (the averages move only at a block's first
/// action). The taker's total output is the same up to the stated dust,
/// and the dust never favours the splitter: split output <= whole output,
/// split fees >= whole fees.
///
/// Stated dust, in atoms of the token received: each piece can lose one
/// atom of fee per fee band or price level it ends in (the fee rounds up
/// per piece) and one atom of output per relay step and per fill (both
/// round to the relay or the maker): at most `pieces * 2 * (1 + price)`
/// with the price rounded up, on top of the whole order's own.
#[test]
fn splitting_an_order_changes_nothing() {
    let mut text = String::new();
    let mut worst = 0f64;
    for mode in [FeeMode::A, FeeMode::B, FeeMode::Flat] {
        for pool in [1_000_000u64, 1_000_000_000] {
            for book in [false, true] {
                for sell in [QUOTE, BASE] {
                    for frac in [2000u64, 100, 12] {
                        let m0 = displaced(mode, pool, book);
                        let amount = pool / frac;
                        let mut whole = m0.clone();
                        assert!(run(&mut whole, Action::Trade { acct: BOB, sell, amount, min_out: 0 }));
                        let w = trade_of(&whole);
                        let px = if sell == QUOTE { 1 } else { 2 };
                        for pieces in [2u64, 10, 100] {
                            if amount / pieces < 20 {
                                continue;
                            }
                            let mut m = m0.clone();
                            let (mut fee, mut sur, mut out) = (0, 0, 0);
                            for i in 0..pieces {
                                let part = if i + 1 == pieces { amount - (amount / pieces) * (pieces - 1) } else { amount / pieces };
                                assert!(run(&mut m, Action::Trade { acct: BOB, sell, amount: part, min_out: 0 }));
                                let t = trade_of(&m);
                                fee += t.0;
                                sur += t.1;
                                out += t.2;
                            }
                            let dust = pieces * 2 * (1 + px);
                            if mode != FeeMode::Flat {
                                assert!(out <= w.2, "{mode:?} pool {pool} book {book} sell {sell} amount {amount} in {pieces}: the splitter got {out}, the whole order {}", w.2);
                                assert!(fee >= w.0, "{mode:?}: the splitter paid less fee: {fee} against {}", w.0);
                            }
                            // The flat fee is shown beside them: it is not asserted (its pieces
                            // route differently between relay and book, as they do today).
                            if mode != FeeMode::Flat {
                                assert!(w.2 - out <= dust, "{mode:?} pool {pool} book {book} sell {sell} amount {amount} in {pieces}: {} atoms apart, stated dust {dust}", w.2 - out);
                            }
                            worst = worst.max((w.2 as f64 - out as f64) / pieces as f64);
                            if pool == 1_000_000_000 && frac == 12 {
                                writeln!(text, "  {mode:?}, {} {} of a {pool} pool{}: whole: out {}, fee {} (surcharge {}); in {pieces} pieces: out {} ({:+}), fee {} ({:+}), surcharge {}", amount, tok(sell), if book { " with resting orders" } else { "" }, w.2, w.0, w.1, out, out as i64 - w.2 as i64, fee, fee as i64 - w.0 as i64, sur).unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    say(10, format!("ORDER SPLITTING (named test splitting_an_order_changes_nothing). One order against the same amount in 2, 10 and 100 pieces in one block, settings A and B, pools of 10^6 and 10^9, with and without resting orders, both directions, three sizes (0.05%, 1% and 8.3% of the pool; the largest crosses the average and several fee bands). Asserted for A and B in every case: the splitter's output is never more, its fees never less, and the difference is at most pieces * 2 * (1 + price rounded up) atoms. The most the splitter lost per piece: {worst:.2} atoms. The 8.3% orders on the 10^9 pool:\n{text}"));
}

/// NAMED TEST. The averages and the variance after ONE gap of n seconds
/// against n single one-second blocks (each with an action that does
/// nothing). Stated rounding: a single step rounds each average's distance
/// to the price towards zero once, in units of 2^-48 of a doubling, so n
/// steps are at most n units nearer the price than the closed form, which
/// is itself within 2 units; the variance, in units of 2^-64, loses at
/// most 2 a step. As a price that is n * 3.6e-15: for a year of seconds,
/// 1.1e-7 (0.00001%).
#[test]
fn one_gap_equals_many_single_steps() {
    let mut text = String::new();
    for mode in [FeeMode::A, FeeMode::B] {
        for n in [1u64, 2, 10, 300, 3_600, 50_000] {
            let mut m = market(params(mode), 1_000_000_000);
            block(&mut m, 1);
            assert!(run(&mut m, Action::Trade { acct: CAROL, sell: QUOTE, amount: 40_000_000, min_out: 0 }));
            block(&mut m, 7);
            assert!(run(&mut m, Action::Trade { acct: CAROL, sell: BASE, amount: 15_000_000, min_out: 0 }));
            let mut one = m.clone();
            block(&mut one, n);
            let mut many = m.clone();
            for _ in 0..n {
                many.apply(&Action::NewBlock { dt: 1 }).unwrap();
                many.apply(&Action::Poke { acct: LP }).unwrap();
            }
            let (a, b) = (one.avg, many.avg);
            let ds = (a.slow - b.slow).abs();
            let df = (a.fast - b.fast).abs();
            let dv = a.var.abs_diff(b.var);
            assert!(ds <= n as i64 + 2 && df <= n as i64 + 2, "{mode:?} n {n}: slow {ds}, fast {df} units apart");
            assert!(dv <= 2 * n as u128 + 2, "{mode:?} n {n}: variance {dv} units apart");
            assert_eq!(a.last, b.last);
            // and the same fee follows from both
            for s in 0..2 {
                let (x, y) = (one.schedule(s), many.schedule(s));
                assert_eq!(x.bands.len(), y.bands.len());
                for (p, q) in x.bands.iter().zip(&y.bands) {
                    assert!(p.1 == q.1 && p.0.abs_diff(q.0) <= 2, "{mode:?} n {n}: fee bands differ: {p:?} {q:?}");
                }
            }
            if mode == FeeMode::A {
                writeln!(text, "  n = {n}: slow average {:.9} against {:.9} ({ds} units of 2^-48 apart, bound {}); fast {df} apart; variance {dv} units of 2^-64 apart (bound {}); spot {:.9}", avg(a.slow), avg(b.slow), n + 2, 2 * n + 2, price(&one)).unwrap();
            }
        }
    }
    say(20, format!("GAP CATCH-UP OF THE AVERAGES (named test one_gap_equals_many_single_steps). One gap of n seconds against n single one-second blocks; asserted: averages within n + 2 units of 2^-48 of a doubling, variance within 2n + 2 units of 2^-64, the fee bands the same to 2 atoms of reserve:\n{text}"));
}

/// What a small trade pays on each side, as the price moves away from the
/// slow average: the fee as a bid and an ask.
#[test]
fn the_fee_as_a_spread() {
    let mut text = String::new();
    for mode in [FeeMode::A, FeeMode::B] {
        let mut m = market(params(mode), 1_000_000_000);
        block(&mut m, 1);
        writeln!(text, "  setting {mode:?} (one deviation is never below {}% of the price; it grows with the moves themselves): marginal fee of the relay's part, parts per million", m.p.dir.vol_floor_ppm as f64 / 10_000.0).unwrap();
        for step in 0..9 {
            let (buy, sell) = (m.marginal_fee_ppm(QUOTE), m.marginal_fee_ppm(BASE));
            let dist = (m.lq() as f64 - (m.avg.slow >> 16) as f64) / m.sigma_q32() as f64;
            let trend = ((m.avg.fast - m.avg.slow) >> 16) as f64 / m.sigma_q32() as f64;
            writeln!(text, "    price {:.4}, one deviation {:.2}%, {dist:+.2} deviations from the slow average, fast against slow {trend:+.2}: buying base pays {buy}, selling base pays {sell}; ask {:.5}, bid {:.5}", price(&m), m.sigma_q32() as f64 / 61_655_541.0, price(&m) / (1.0 - buy as f64 / 1e6), price(&m) * (1.0 - sell as f64 / 1e6)).unwrap();
            if mode == FeeMode::A {
                assert!(if dist > 0.01 { sell == 0 && buy >= 2000 } else { true });
            }
            // push the price up by about a third of a percent and let 30 seconds pass
            assert!(run(&mut m, Action::Trade { acct: CAROL, sell: QUOTE, amount: 1_800_000, min_out: 0 }));
            let _ = step;
            block(&mut m, 30);
        }
    }
    say(30, format!("THE FEE AS A SPREAD. A buyer pushes the price up by about 0.35% every 30 seconds; what the next small trade pays on each side:\n{text}"));
}

/// Covers pay the base fee only, whatever the setting: the batch's fee is
/// the flat taker fee on what the cover paid, and the bounds count it.
#[test]
fn covers_pay_the_base_fee_only() {
    for mode in [FeeMode::A, FeeMode::B] {
        let mut m = market(params(mode), 1_000_000);
        let mut level = m.min_creation_level(QUOTE).unwrap();
        while m.clone().apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 80_000, level }).is_err() {
            level += m.p.ratio_stride;
        }
        assert!(run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 80_000, level }));
        block(&mut m, 60);
        // a sale with a limit crosses alice's level: away from the average, surcharged; her cover is not
        assert!(run(&mut m, Action::Trade { acct: BOB, sell: BASE, amount: 400_000, min_out: 1 }));
        let b = m.events.iter().find_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).expect("alice is covered");
        let paid = b.sold - b.fee;
        assert_eq!(b.fee, m.fee_on(paid), "{mode:?}: a cover pays the flat base fee");
        let t = trade_of(&m);
        if mode == FeeMode::A {
            assert!(t.1 > 0, "the taker's own relay part is surcharged");
        }
        say(40, format!("COVERS AT THE BASE FEE, setting {mode:?}: bob's sale of 400,000 base crosses alice's level; her cover bought {} quote for {} base and paid a fee of {} ({}% of it: the base fee); bob's own trade paid {} in fees, of which {} surcharge.", b.bought, paid, b.fee, m.p.taker_fee_ppm as f64 / 10_000.0, t.0, t.1));
    }
}
