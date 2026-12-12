//! Rules revision 4: the numbers marked SWEEP that solvency depends on.
//! Each cell is a random search (S1 to S4 after every action) and the
//! stress mix with long gaps; a cell is clean when nothing beyond rounding
//! dust was found. Written to findings/r4-sweep-solvency.txt.
use exchange_margin_model::gen::*;
use exchange_margin_model::params::*;
use std::fmt::Write;

fn bad(n: &str) -> bool {
    n.starts_with("S2-") || n.starts_with("S3-") || n == "S4-equity-not-redeemable" || n.starts_with("S4-drain")
}
/// (solvency findings, S1 failures, worst shortfall text) over the usual mix and long gaps.
fn cell(p: &Params, seeds: u64) -> (u64, u64) {
    let (mut n, mut s1) = (0, 0);
    for mix in [Mix::Usual, Mix::LongGaps] {
        for seed in 0..seeds {
            let r = random_run_in(p.clone(), seed, 3000, 0, mix);
            s1 += u64::from(r.hard.is_some());
            n += r.soft.iter().filter(|s| bad(s.0)).count() as u64;
        }
    }
    (n, s1)
}

#[test]
fn the_maintenance_margin_against_the_speed_limit() {
    let d = Params::default();
    let mut out = String::from("MAINTENANCE MARGIN AGAINST THE SPEED LIMIT (rules r4 default otherwise). Each cell: solvency findings beyond rounding dust (S2 to S4) / runs stopped by S1, in 2 x 24 seeds x 3000 actions (usual mix and long gaps). The relay may stand as far as the speed limit from the average the trigger values it at, so a line needs that much margin, and a little more: the limit is in log price (5% is a factor of 1.0513) and the cover has its own slippage.\n  | speed limit | margin 0 | half the limit | the limit | 1.1 x the limit | 1.5 x the limit |\n  |---|---|---|---|---|---|\n");
    for speed in [5_000u64, 10_000, 20_000, 50_000, 100_000] {
        write!(out, "  | {}% |", speed as f64 / 1e4).unwrap();
        for tenths in [0u64, 5, 10, 11, 15] {
            let (n, s1) = cell(&Params { speed_ppm: speed, maint_margin_ppm: speed * tenths / 10, ..d.clone() }, 24);
            write!(out, " {n} / {s1} |").unwrap();
            if speed == d.speed_ppm && tenths == 11 {
                assert_eq!((n, s1), (0, 0), "the default cell must be clean");
            }
        }
        out.push('\n');
    }
    out.push_str("\nTHE TRIGGER'S REFERENCE against the speed limit, margin 5.5%: the same count.\n  | speed limit | average, covers carry it (default) | average as written | worse of spot and average | spot |\n  |---|---|---|---|---|\n");
    for speed in [50_000u64, 0] {
        // margin as the default's (the speed limit's own where it is 2%)
        write!(out, "  | {} |", if speed == 0 { "none".to_string() } else { format!("{}%", speed as f64 / 1e4) }).unwrap();
        for t in [TriggerRef::AverageWithCovers, TriggerRef::Average, TriggerRef::WorseOfSpotAndAverage, TriggerRef::Spot] {
            let (n, s1) = cell(&Params { speed_ppm: speed, trigger_ref: t, ..d.clone() }, 24);
            write!(out, " {n} / {s1} |").unwrap();
        }
        out.push('\n');
    }
    println!("{out}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-sweep-solvency.txt"), &out).unwrap();
}
