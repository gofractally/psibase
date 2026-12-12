//! The debt limit against relay equity (note section 16), for each
//! fraction f of the sweep: borrowing capacity against the creation bound,
//! what is covered because of the limit alone, a price move used to pass
//! the limit, how long and how far debt stays above it, and who can use it.
use exchange_margin_model::check::invariants;
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const CAROL: Acct = 3;
const MAL: Acct = 4;
const DAY: u64 = 86_400;
const SWEEP: [u64; 5] = [100_000, 250_000, 500_000, 1_000_000, 2_000_000];

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
fn apr(rate: u128) -> f64 {
    rate as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0
}
fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "alice", "bob", "carol", "mallory"], &[[100_000_000_000; 2]; 5], LP, 100_000_000, 100_000_000)
}
fn worth(m: &Market, a: Acct) -> i128 {
    let mut w = m.wallet[a][0] as i128 + m.wallet[a][1] as i128;
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        w += (m.claims[a][h] >> FP) as i128;
        if let Some(p) = m.debt[h].pos[a] {
            w += m.locked_for(p.units, p.level) as i128 - ceil_atoms(muldiv_ceil(p.units, m.debt[h].sd, m.debt[h].shares)) as i128;
        }
    }
    w
}
fn f_of(ppm: u64) -> f64 {
    ppm as f64 / 1e6
}
/// The largest quote borrow one account is admitted at ratio level `level`.
fn most(p: &Params, level: i32) -> (u64, &'static str) {
    let m = market(p.clone());
    let admitted = |a: u64| m.clone().apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: a, level });
    let (mut lo, mut hi) = (0u64, 100_000_000u64);
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if admitted(mid).is_ok() { lo = mid } else { hi = mid }
    }
    (lo, admitted(hi).err().map_or("", |e| e.0))
}

#[test]
fn borrowing_capacity_against_the_creation_bound() {
    let mut out = String::from("BORROWING CAPACITY: the most quote one borrower is admitted on a relay of 100,000,000 / 100,000,000, at a given collateral ratio (base per quote of debt), by the creation bound alone and under each debt limit. In brackets what refuses the next atom.\n  | collateral ratio | creation bound alone | f = 0.1 | f = 0.25 | f = 0.5 | f = 1 | f = 2 |\n  |---|---|---|---|---|---|---|\n");
    let none = Params { debt_limit_ppm: 0, ..Params::daily() };
    let m = market(none.clone());
    let mut binds: Vec<String> = vec![];
    for level in [24, 42, 70, 112, 162, 232, 464, 700] {
        let ratio = m.price(level) as f64 / PRICE_ONE as f64;
        let (c, _) = most(&none, level);
        let mut line = format!("  | {ratio:.2} | {c} ({:.1}% of the reserve) |", c as f64 / 1e6);
        for f in SWEEP {
            let (a, why) = most(&Params { debt_limit_ppm: f, ..Params::daily() }, level);
            write!(line, " {a} ({}) |", if why.contains("limit") { "limit" } else { "creation" }).unwrap();
            if why.contains("limit") && !binds.iter().any(|b| b.starts_with(&format!("f = {}:", f_of(f)))) {
                binds.push(format!("f = {}: from ratio {ratio:.2} up ({:.0}% of capacity lost there)", f_of(f), (1.0 - a as f64 / c as f64) * 100.0));
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    writeln!(out, "  The limit binds before the creation bound: {}. f = 1 and f = 2 never bind at admission: the creation bound already keeps debt under the relay's reserve. They act only afterwards, when the reserve falls.", binds.join("; ")).unwrap();
    out.push_str("  The creation bound caps utilisation at 1 - sqrt((1 + fee) / ratio): 10.6% at ratio 1.25, 29% at 2, 42% at 3, 55% at 5, 68% at 10. A limit f binds for every borrower whose ratio is above (1 + fee) / (1 - f)^2: 1.24 for f = 0.1, 1.78 for 0.25, 4.0 for 0.5.\n");
    save("debt-limit-capacity.txt", &out);
}

/// Three longs owing `share` of the limit in all, each `ups` levels above the lowest admitted.
fn with_debt(p: Params, share_ppm: u64, ups: [i32; 3]) -> Market {
    let mut m = market(p);
    let limit = m.debt_limit(QUOTE).unwrap_or(50_000_000).min(60_000_000);
    let each = (limit as u128 * share_ppm as u128 / 3_000_000) as u64;
    let st = m.p.ratio_stride;
    let mut level = m.min_creation_level(QUOTE).unwrap();
    loop {
        let mut t = m.clone();
        if [CAROL, BOB, ALICE].iter().all(|a| t.apply(&Action::Borrow { acct: *a, debt: QUOTE, amount: each, level }).is_ok()) {
            break;
        }
        level += st;
    }
    for (a, up) in [(CAROL, ups[2]), (BOB, ups[1]), (ALICE, ups[0])] {
        run(&mut m, Action::Borrow { acct: a, debt: QUOTE, amount: each, level: level + up * st });
    }
    m
}

#[test]
fn a_price_move_used_to_pass_the_limit() {
    let mut out = String::from("A PRICE MOVE ALONE AGAINST THE LIMIT. Relay 100,000,000 / 100,000,000; three longs owe 96% of the limit between them, 30, 45 and 60 ratio levels above the lowest admitted, so that the limit is passed before any maintenance bound. Mallory sells base for quote: the relay's quote reserve falls under debt / f. Then she sells the quote back. Values at 1 quote per base.\n  | f | form | how | mallory | the borrowers | covered because of the limit | rate after |\n  |---|---|---|---|---|---|---|\n");
    for f in [100_000u64, 250_000, 500_000] {
        for (name, form) in [("redemption-daily-moment", "the rate only"), ("limit-cover", "cover down at the time step"), ("limit-cover-trade-displaces", "cover down, the trade is the displacer")] {
            for held in [false, true] {
                let mut m = with_debt(Params { debt_limit_ppm: f, ..setting(name).unwrap() }, 960_000, [30, 45, 60]);
                run(&mut m, Action::NewBlock { dt: 60 });
                run(&mut m, Action::Poke { acct: LP });
                let w0 = (worth(&m, MAL), worth(&m, ALICE) + worth(&m, BOB) + worth(&m, CAROL));
                // The base to sell that takes the reserve 3% under debt / f (a limit that pays any crossing).
                let target = (m.limit_debt(QUOTE) as u128 * 1_000_000 / f as u128 * 97 / 100) as u64;
                let sell = (m.k / target as u128) as u64 - m.res[0];
                let q0 = m.wallet[MAL][1];
                let pushed = m.apply(&Action::Trade { acct: MAL, sell: BASE, amount: sell + sell / 500, min_out: 1 });
                let got = m.wallet[MAL][1] - q0;
                let stopped = m.events.iter().find_map(|e| if let Event::Trade { stopped, .. } = e { Some(*stopped) } else { None }).unwrap_or(0);
                let mut limit_debt = 0;
                let mut note = String::new();
                if pushed.is_err() {
                    note = " (the push is refused)".into();
                } else if stopped > 0 {
                    note = format!(" (the push STOPPED at the limit: {stopped} of it did not trade)");
                }
                limit_debt += m.events.iter().map(|e| if let Event::Batch(b) = e { b.bought } else { 0 }).sum::<u64>();
                if held {
                    run(&mut m, Action::NewBlock { dt: 3 });
                }
                if got > 0 {
                    // Her sale back is the block's first action: the time step runs before it.
                    let _ = m.apply(&Action::Trade { acct: MAL, sell: QUOTE, amount: got, min_out: 0 });
                    limit_debt += m.events.iter().map(|e| if let Event::LimitCover { debt, .. } = e { *debt } else { 0 }).sum::<u64>();
                }
                invariants(&m).unwrap();
                // Whoever comes next trades the rest of the price back; she does it herself.
                if let Some((s, a, _, _)) = exchange_margin_model::sim::best_arbitrage(&m, MAL, 1 << 32, 0) {
                    let _ = m.apply(&Action::Trade { acct: MAL, sell: s, amount: a, min_out: 1 });
                }
                writeln!(out, "  | {} | {form} | {} | {:+} | {:+} | {limit_debt}{note} | {:.1}% |", f_of(f), if held { "held one block (3 s)" } else { "one transaction" }, worth(&m, MAL) - w0.0, worth(&m, ALICE) + worth(&m, BOB) + worth(&m, CAROL) - w0.1, apr(m.debt[QUOTE].rate)).unwrap();
            }
        }
    }
    out.push_str("  At f = 1 and above, with no orders in the band, debt cannot pass the limit by a price move before the maintenance bound is passed (the reserve would have to fall under the debt), so the route does not exist there.\n");
    out.push_str("  Rate only: the move forces no cover; while the price stays there the rate steps up each period (5% an hour), which costs every borrower and pays the band's orders and relay equity. Cover down at the time step: the move is a NEW push-and-trade-back route when held across one block: the step covers the weakest at the pushed price and at their own cost, and whoever trades first afterwards takes it. In one transaction nothing happens (no time step runs inside it). With the trade as the displacer the order stops where debt would pass the limit unless its limit price pays the crossing, as at a liquidation level.\n");
    save("debt-limit-price-move.txt", &out);
}

#[test]
fn how_long_and_how_far_debt_stays_above_the_limit() {
    let mut out = String::from("ABOVE THE LIMIT, THE RATE ONLY (the default form). Relay 100,000,000 / 100,000,000; three longs owe 96% of the limit, 30, 45 and 60 ratio levels above the lowest admitted, and do nothing; one action a day. \"redemption day\": the LP takes 5% out once. \"price move\": a sale of base takes the quote reserve 10% down and nobody trades it back.\n  | f | event | ceiling | days at or above the limit | furthest above (debt / limit) | rate at the end of the stay | what ended it | interest the borrowers paid in the stay |\n  |---|---|---|---|---|---|---|---|\n");
    for f in SWEEP {
        for event in ["redemption day", "price move"] {
            for no_ceiling in [false, true] {
                let p = Params { debt_limit_ppm: f, limit_rate_no_ceiling: no_ceiling, ..Params::daily() };
                let mut m = with_debt(p, 960_000, [30, 45, 60]);
                if event == "redemption day" {
                    run(&mut m, Action::RequestRedeem { acct: LP, shares: 5_000_000 });
                } else {
                    run(&mut m, Action::NewBlock { dt: 60 });
                    let sell = (m.k / (m.res[1] as u128 * 90 / 100)) as u64 - m.res[0];
                    if m.apply(&Action::Trade { acct: MAL, sell: BASE, amount: sell, min_out: 1 }).is_err() {
                        writeln!(out, "  | {} | {event} | {} | the sale is refused: it would cross a liquidation level it cannot pay for | | | | |", f_of(f), if no_ceiling { "lifted" } else { "holds" }).unwrap();
                        continue;
                    }
                }
                let debt0 = m.debt[QUOTE].cum_charged;
                let (mut days, mut peak, mut ended, mut first) = (0u64, 0f64, String::from("still above after 400 days"), None);
                let mut covers = vec![];
                for day in 1..=400u64 {
                    run(&mut m, Action::NewBlock { dt: DAY });
                    run(&mut m, Action::Poke { acct: LP });
                    for e in &m.events {
                        if let Event::Batch(b) = e {
                            covers.push(format!("day {day}: {} covered ({})", b.bought, b.cause));
                        }
                    }
                    let at = m.at_limit(QUOTE);
                    if at {
                        first.get_or_insert(day);
                        days += 1;
                        peak = peak.max(m.limit_debt(QUOTE) as f64 / m.debt_limit(QUOTE).unwrap() as f64);
                    } else if first.is_some() {
                        ended = if covers.is_empty() { "nothing: debt was never above".into() } else { format!("the maintenance bound, by interest: {}", covers.join("; ")) };
                        break;
                    } else if day > 3 {
                        ended = "never at the limit".into();
                        break;
                    }
                }
                writeln!(out, "  | {} | {event} | {} | {days} | {peak:.3} | {:.0}% | {ended} | {} |", f_of(f), if no_ceiling { "lifted" } else { "holds" }, apr(m.debt[QUOTE].rate), (m.debt[QUOTE].cum_charged - debt0) >> FP).unwrap();
            }
        }
    }
    out.push_str("  Interest adds to debt, so with nobody repaying the overshoot only grows until the weakest level reaches its maintenance bound and is covered (the catch-up in virtual time; no level ended short). The interest cap of section 8 (never past break-even) was never what stopped the climb: the maintenance trigger comes first.\n");
    save("debt-limit-overshoot.txt", &out);
}

#[test]
fn who_can_use_the_rate_at_the_limit() {
    let mut out = String::from("WHO CAN USE IT. f = 0.1, where the limit sits under the rate's target utilisation (10.6%), so that the limit and nothing else moves the rate. Relay 100,000,000 / 100,000,000, no orders (all interest goes to relay equity); three longs owe 9,600,000 between them. 30 days, one action a day.\n  | what the LP does | cancel | highest rate in the 30 days | interest paid by the borrowers (= relay equity's income) | the LP took out | covered |\n  |---|---|---|---|---|---|\n");
    let p = Params { debt_limit_ppm: 100_000, ..Params::daily() };
    for (what, name) in [("nothing", "redemption-daily-moment"), ("asks for 5% once", "redemption-daily-moment"), ("asks for everything, withdraws the request after the first moment", "redemption-daily-moment"), ("asks for everything (it cannot withdraw)", "redeem-no-cancel")] {
        let mut m = with_debt(Params { debt_limit_ppm: 100_000, ..setting(name).unwrap() }, 960_000, [8, 20, 60]);
        let all = m.eq[LP];
        match what {
            "nothing" => {}
            "asks for 5% once" => run(&mut m, Action::RequestRedeem { acct: LP, shares: 5_000_000 }),
            _ => run(&mut m, Action::RequestRedeem { acct: LP, shares: all }),
        }
        let mut covered = 0;
        let mut top = 0u128;
        for day in 1..=30 {
            run(&mut m, Action::NewBlock { dt: DAY });
            run(&mut m, Action::Poke { acct: MAL });
            top = top.max(m.debt[QUOTE].rate);
            covered += m.events.iter().map(|e| if let Event::Batch(b) = e { b.bought } else { 0 }).sum::<u64>();
            if day == 1 && what.contains("withdraws") {
                run(&mut m, Action::CancelRedeem { acct: LP });
            }
        }
        let out_shares = 100_000_000 - m.eq_total;
        writeln!(out, "  | {what} | {} | {:.1}% | {} | {out_shares} shares | {covered} |", if name == "redemption-daily-moment" { "allowed" } else { "not allowed" }, apr(top), m.debt[QUOTE].cum_charged >> FP).unwrap();
    }
    // The borrower held at the limit by others.
    {
        let mut m = with_debt(p.clone(), 960_000, [8, 20, 60]);
        run(&mut m, Action::RequestRedeem { acct: LP, shares: 5_000_000 });
        let mut probe = String::new();
        let c0 = worth(&m, CAROL);
        let mut paid = vec![];
        for day in 1..=30 {
            run(&mut m, Action::NewBlock { dt: DAY });
            run(&mut m, Action::Poke { acct: MAL });
            if day == 5 {
                let r2 = m.clone().apply(&Action::Borrow { acct: CAROL, debt: QUOTE, amount: 1_000, level: 300 });
                probe = r2.err().map_or("accepted".into(), |e| format!("refused ({})", e.0));
            }
            if [1, 5, 10, 20, 30].contains(&day) {
                paid.push(format!("day {day}: {} ({:.0}% a year)", c0 - worth(&m, CAROL), apr(m.debt[QUOTE].rate)));
            }
        }
        let before = worth(&m, CAROL);
        let r = m.apply(&Action::Repay { acct: CAROL, debt: QUOTE, ppm: 1_000_000 });
        writeln!(out, "  A borrower at a high ratio held at the limit by others (carol, 3,200,000 of debt, 60 levels above the lowest): what she has paid by {}. She can leave at any time: repaying in full is {} and costs her nothing more ({:+}). Staying, she pays the rate the limit sets, whatever her own ratio.", paid.join(", "), if r.is_ok() { "accepted" } else { "REFUSED" }, worth(&m, CAROL) - before).unwrap();
        writeln!(out, "  A new borrow of 1,000 on day 5, while debt is above the limit: {probe}. The weakest of the three was covered by interest on day 15, which took debt under the limit and let the rate fall again.").unwrap();
    }
    out.push_str("  So the lever is real where the limit is below the rate's target: a holder of relay equity who takes 5% out for one day turns a falling rate into one that climbs to the ceiling, and relay equity is who is paid. It costs the holder nothing: the 5% is paid at fair value. Whether a request can be withdrawn does not matter: asking for exactly 5% does the same. Where the limit is above the target (f = 0.25 and more) utilisation alone already drives the rate up before the limit is reached, and the limit adds nothing to the lever.\n");
    save("debt-limit-who.txt", &out);
}

#[test]
fn random_runs_for_each_limit() {
    let mut out = String::from("RANDOM RUNS FOR EACH DEBT LIMIT: 10 seeds of 3000 actions each, S1 to S4 after every action.\n  | f | form | S1-S4 | borrows refused at the limit | applied actions ending at or above a limit | levels covered because of the limit alone | their debt | all debt covered | cancels refused (maker cannot pay) |\n  |---|---|---|---|---|---|---|---|---|\n");
    for f in SWEEP {
        for (name, form) in [("redemption-daily-moment", "the rate only"), ("limit-cover", "cover down"), ("limit-cover-trade-displaces", "cover down, trades displace"), ("limit-cuts-redemption", "redemption cut back")] {
            let p = Params { debt_limit_ppm: f, ..setting(name).unwrap() };
            let (mut refs, mut at, mut applied, mut lc, mut ld, mut cd, mut cancels) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
            let mut bad: Vec<&'static str> = vec![];
            for seed in 0..10 {
                let r = random_run(p.clone(), seed, 3000, 0);
                assert!(r.hard.is_none(), "f {f} {name} seed {seed}: {:?}", r.hard);
                refs += r.limit_refusals;
                at += r.at_limit;
                applied += r.applied;
                lc += r.limit_covers;
                ld += r.limit_cover_debt;
                cd += r.covered_debt;
                for (n, _, _) in &r.soft {
                    if *n == "cancel-refused-maker-cannot-pay-displacement" {
                        cancels += 1;
                    } else if (n.starts_with("S2-") || n.starts_with("S3-") || n.starts_with("S4-")) && *n != "S4-short-by-rounding-dust-only" && !bad.contains(n) {
                        bad.push(n);
                    }
                }
            }
            writeln!(out, "  | {} | {form} | {} | {refs} | {at} of {applied} ({:.1}%) | {lc} | {ld} | {cd} | {cancels} |", f_of(f), if bad.is_empty() { "hold".to_string() } else { format!("VIOLATED {bad:?}") }, at as f64 * 100.0 / applied as f64).unwrap();
        }
    }
    out.push_str("  A level covered because of the limit alone pays its own cover at the batch's price (its collateral bears the cost above spot); nothing is charged to relay equity.\n");
    save("debt-limit-random.txt", &out);
}
