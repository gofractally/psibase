//! Stage 5: the price grid for limit orders. A price has at most k
//! significant binary digits; k = N near the slow average and one less per
//! doubling of distance from it, never under K_MIN. Results in findings/r4-grid.txt.
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use std::fmt::Write;

fn grid(n: u32, d0: u64, kmin: u32) -> Params {
    Params { grid: Grid::SigBits, grid_n: n, grid_d0_ppm: d0, grid_kmin: kmin, ..Params::default() }
}
fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "a"], &[[100_000_000_000; 2]; 2], 0, 100_000_000, 100_000_000)
}
const NONE: u64 = 1_000_000_000_000;

#[test]
fn an_order_never_falls_off_the_grid() {
    for n in 9..=12u32 {
        let m = market(grid(n, 10_000, 3));
        let half = 1i32 << (n - 1);
        // Coarse prices are fine prices: a tick with k bits has k + 1 bits.
        for t in -3 * half..3 * half {
            let r = t.rem_euclid(half) as u32;
            for k in 3..n {
                if r % (1 << (n - k)) == 0 {
                    assert_eq!(r % (1 << (n - k - 1)), 0);
                }
            }
        }
        // Placed far away, still placeable wherever the reference goes: move the average over the whole range.
        let placed: Vec<i32> = (-2 * half..2 * half).filter(|t| m.grid_ok(*t)).collect();
        assert!(placed.len() > 20);
        for shift in [-3i64, -1, 0, 1, 2] {
            let mut c = m.clone();
            c.avg.slow += shift << 47; // half a doubling per unit
            for t in &placed {
                let bits = c.grid_bits(*t);
                let r = t.rem_euclid(half) as u32;
                // It was placed with at most `was` bits; wherever the reference is now, the order's own price is unchanged and exact.
                let was = m.grid_bits(*t);
                assert_eq!(r % (1 << (n - was)), 0);
                // And if the grid there is now FINER or equal, it is still a grid price.
                if bits >= was {
                    assert!(c.grid_ok(*t), "n {n} tick {t}");
                }
            }
        }
    }
}

#[test]
fn the_grid_swept() {
    let mut out = String::from("THE PRICE GRID FOR LIMIT ORDERS (rules r4, dated sections). A price has at most k significant bits; k = N within D0 of the slow average, one less per doubling of distance, never under K_MIN. Coarse prices are a subset of fine ones (test an_order_never_falls_off_the_grid). The model's earlier grid was geometric: tick i = 1.01^i, 1% between neighbours everywhere, 70 prices per doubling of price.\n\n1. TICK SIZE at the reference, and what stepping ONE tick ahead of a pooled level gives up, against the taker fee (0.1%) and the narrowest surcharge step (a quarter of a deviation: 0.0625% at the volatility floor).\n  | N | tick near the reference | in taker fees | in surcharge steps |\n  |---|---|---|---|\n");
    for n in 9..=12u32 {
        let (lo, hi) = (100.0 / (1u64 << n) as f64, 100.0 / (1u64 << (n - 1)) as f64);
        writeln!(out, "  | {n} | {lo:.3}% to {hi:.3}% of the price | {:.1} to {:.1} | {:.1} to {:.1} |", lo / 0.1, hi / 0.1, lo / 0.0625, hi / 0.0625).unwrap();
    }
    out.push_str("  Further out the tick doubles with each doubling of distance, so one tick is about the same SHARE OF THE DISTANCE everywhere: D0 / 2^(N-1) of it at the least.\n\n2. PLACEABLE PRICES by distance from the reference (below it; above is the same to rounding). Reference 1.0.\n  | N | D0 | K_MIN | within 1% | 1-2% | 2-5% | 5-10% | 10-25% | 25-50% | 50-90% | all down to -90% | tick at 2% / 10% / 50% away (% of price) |\n  |---|---|---|---|---|---|---|---|---|---|---|---|\n");
    let bands = [(0u128, 10_000u128), (10_000, 20_000), (20_000, 50_000), (50_000, 100_000), (100_000, 250_000), (250_000, 500_000), (500_000, 900_000)];
    for (n, d0, kmin) in [(9, 10_000, 4), (10, 10_000, 4), (11, 10_000, 4), (12, 10_000, 4), (10, 10_000, 2), (10, 10_000, 6), (10, 10_000, 8), (10, 50_000, 4), (10, 100_000, 4), (10, NONE, 4), (17, 10_000, 4)] {
        let p = Params { grid_octaves: 5, ..grid(n, d0, kmin) };
        let m = market(p);
        let mut counts = [0u64; 7];
        let mut tick_at = [0f64; 3];
        let mut prev: Option<u128> = None;
        let lowest = -(5i32 << (n - 1));
        for t in (lowest..=0).rev() {
            if !m.grid_ok(t) {
                continue;
            }
            let pr = m.price(t);
            let dist = (PRICE_ONE - pr) * 1_000_000 / PRICE_ONE;
            for (i, (lo, hi)) in bands.iter().enumerate() {
                if dist > *lo && dist <= *hi {
                    counts[i] += 1;
                }
            }
            if let Some(pp) = prev {
                let step = (pp - pr) as f64 * 100.0 / pp as f64;
                for (i, at) in [20_000u128, 100_000, 500_000].iter().enumerate() {
                    if dist >= *at && tick_at[i] == 0.0 {
                        tick_at[i] = step;
                    }
                }
            }
            prev = Some(pr);
        }
        writeln!(out, "  | {n} | {} | {kmin} | {} | {} | {} | {} | {} | {} | {} | {} | {:.2} / {:.2} / {:.2} |", if d0 == NONE { "no distance rule".to_string() } else { format!("{}%", d0 as f64 / 1e4) }, counts[0], counts[1], counts[2], counts[3], counts[4], counts[5], counts[6], counts.iter().sum::<u64>(), tick_at[0], tick_at[1], tick_at[2]).unwrap();
    }
    out.push_str("  'All down to -90%' bounds every walk over price levels on one side: the edge, a cover's fills and the level cap of the book all walk at most that many levels (the model also caps a side at 64 occupied levels).\n\n3. LIVE LEVELS AND THE WALKS in random runs (12 seeds x 3000 actions; orders placed 0.05% to 30% from the price, the same draws for every grid). 'Makers per level': resting orders over occupied levels, the measure of grouping. 'Edge walk': price levels read to find the edge.\n  | N | D0 | K_MIN | occupied levels a side: mean / most | makers per level | posts refused at the 64-level cap | edge walk: mean / most | S1-S4 findings |\n  |---|---|---|---|---|---|---|---|\n");
    for (n, d0, kmin) in [(9, 10_000, 4), (10, 10_000, 4), (11, 10_000, 4), (12, 10_000, 4), (10, 10_000, 2), (10, 10_000, 6), (10, 50_000, 4), (10, 100_000, 4), (10, NONE, 4), (0, 0, 0)] {
        let p = if n == 0 { Params { grid: Grid::Geometric, ..Params::default() } } else { grid(n, d0, kmin) };
        let (mut lv_sum, mut lv_max, mut samples, mut makers, mut capped, mut walk_sum, mut walk_max, mut walks, mut findings) = (0u64, 0usize, 0u64, 0u64, 0u64, 0u64, 0usize, 0u64, 0u64);
        for seed in 0..12u64 {
            let mut m = start(p.clone(), seed);
            let mut r = Rng::new(seed);
            let mut steps = 0;
            while steps < 3000 {
                for a in next_actions(&m, &mut r) {
                    steps += 1;
                    let f = exchange_margin_model::check::apply_checked(&mut m, &a, exchange_margin_model::check::Depth::Solvency);
                    assert!(f.hard.is_none(), "{:?}", f.hard);
                    findings += f.soft.iter().filter(|s| s.0.starts_with("S2-") || s.0.starts_with("S3-") || s.0.starts_with("S4-eq") || s.0.starts_with("S4-drain")).count() as u64;
                    capped += u64::from(f.refused == Some("post: price level cap"));
                    for h in 0..2 {
                        lv_sum += m.book[h].len() as u64;
                        lv_max = lv_max.max(m.book[h].len());
                        makers += m.book[h].values().map(|l| l.makers.len() as u64).sum::<u64>();
                        samples += 1;
                        if m.debt[h].shares > 0 {
                            let w = m.r4_edge(h).walked;
                            walk_sum += w as u64;
                            walk_max = walk_max.max(w);
                            walks += 1;
                        }
                    }
                }
            }
        }
        let label = if n == 0 { "geometric 1.01 (the earlier grid) | - | -".to_string() } else { format!("{n} | {} | {kmin}", if d0 == NONE { "no distance rule".to_string() } else { format!("{}%", d0 as f64 / 1e4) }) };
        writeln!(out, "  | {label} | {:.1} / {lv_max} | {:.2} | {capped} | {:.1} / {walk_max} | {findings} |", lv_sum as f64 / samples as f64, makers as f64 / lv_sum.max(1) as f64, walk_sum as f64 / walks.max(1) as f64).unwrap();
    }
    println!("{out}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-grid.txt"), &out).unwrap();
}
