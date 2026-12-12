//! A run on the pool: every LP asks for everything at once and 5% of the
//! pool leaves a day, for 130 days, in four cases: borrowers and makers
//! all stay; borrowers repay over time; makers cancel their band orders;
//! new equity arrives on some days. Values at 1 quote per base.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;

const LP: Acct = 0;
const LPB: Acct = 1;
const LPC: Acct = 2;
const LPD: Acct = 3;
const ALICE: Acct = 4;
const BOB: Acct = 5;
const CAROL: Acct = 6;
const DAVE: Acct = 7;
const MAKER: Acct = 8;
const DEP: Acct = 9;
const DAY: u64 = 86_400;
const NAMES: [&str; 10] = ["lp", "lp-b", "lp-c", "lp-d", "alice", "bob", "carol", "dave", "maker", "depositor"];

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}

/// One day. Under the continuous rule a block every 600 s (the most one
/// payout stands for), each with one action; else one block. The events of all of them.
fn day_step(m: &mut Market, who: Acct) -> Vec<Event> {
    let n = if m.p.redeem_rule == RedeemRule::Continuous { DAY / m.p.redeem_gap_cap.min(DAY) } else { 1 };
    let mut evs = vec![];
    for _ in 0..n {
        run(m, Action::NewBlock { dt: DAY / n });
        run(m, Action::Poke { acct: who });
        evs.extend(m.events.iter().cloned());
    }
    evs
}
fn apr(rate: u128) -> f64 {
    rate as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0
}
fn debt_of(m: &Market, d: usize, a: Acct) -> u64 {
    m.debt[d].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[d].sd, m.debt[d].shares)))
}
/// Relay 100,000,000 / 100,000,000 held 25% each by four LPs. Three longs
/// owe 8,000,000 quote each, at the lowest admitted level and 6 and 20
/// levels above it; dave is short 6,000,000 base. The maker rests two bids
/// and an ask of 10,000,000 each near the price.
fn start(p: Params) -> (Market, [i32; 3]) {
    let mut m = Market::genesis(p, &NAMES, &[[10_000_000_000; 2]; 10], LP, 100_000_000, 100_000_000);
    for a in [LPB, LPC, LPD] {
        run(&mut m, Action::TransferShares { acct: LP, to: a, shares: 25_000_000 });
    }
    let st = m.p.ratio_stride;
    // 8,000,000 each, or a third of 96% of the debt limit where that is less.
    let each = m.debt_limit(QUOTE).map_or(8_000_000, |l| (l * 32 / 100).min(8_000_000));
    let short = m.debt_limit(BASE).map_or(6_000_000, |l| (l * 60 / 100).min(6_000_000));
    let mut level = m.min_creation_level(QUOTE).unwrap();
    loop {
        assert!(level < m.p.ticks);
        let mut t = m.clone();
        if [CAROL, BOB, ALICE].iter().all(|a| t.apply(&Action::Borrow { acct: *a, debt: QUOTE, amount: each, level }).is_ok() && !t.events.iter().any(|e| matches!(e, Event::Batch(_)))) {
            break;
        }
        level += st;
    }
    for (a, up) in [(CAROL, 20), (BOB, 6), (ALICE, 0)] {
        run(&mut m, Action::Borrow { acct: a, debt: QUOTE, amount: each, level: level + up * st });
    }
    let mut lb = m.min_creation_level(BASE).unwrap();
    while m.clone().apply(&Action::Borrow { acct: DAVE, debt: BASE, amount: short, level: lb + 4 * st }).is_err() {
        lb += st;
        assert!(lb < m.p.ticks);
    }
    run(&mut m, Action::Borrow { acct: DAVE, debt: BASE, amount: short, level: lb + 4 * st });
    let spot = m.spot_tick();
    let ticks = [spot - 3, spot - 10, spot + 4];
    run(&mut m, Action::Post { acct: MAKER, hold: QUOTE, tick: ticks[0], amount: 10_000_000 });
    run(&mut m, Action::Post { acct: MAKER, hold: QUOTE, tick: ticks[1], amount: 10_000_000 });
    run(&mut m, Action::Post { acct: MAKER, hold: BASE, tick: ticks[2], amount: 10_000_000 });
    (m, ticks)
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Stay,
    Repay,
    Cancel,
    Equity,
}

/// What cancelling each of the maker's orders would cost today, on a copy: (cost over the order's size, or None if refused).
fn cancel_costs(m: &Market, ticks: &[i32; 3]) -> Vec<Option<f64>> {
    let mut v = vec![];
    for (i, t) in ticks.iter().enumerate() {
        let hold = if i < 2 { QUOTE } else { BASE };
        let Some(size) = m.order_size(MAKER, hold, *t) else { continue };
        let mut c = m.clone();
        match c.apply(&Action::Cancel { acct: MAKER, hold, tick: *t }) {
            Ok(()) => v.push(Some(c.events.iter().map(|e| if let Event::Batch(b) = e { b.displacer_paid } else { 0 }).sum::<u64>() as f64 / size as f64)),
            Err(_) => v.push(None),
        }
    }
    v
}

struct Outcome {
    text: String,
    per_share: [f64; 4],
    covered_days: Vec<u64>,
}

/// `requests`: the day each of the four LPs asks for all its shares.
fn pool_run(label: &str, p: Params, case: Case, requests: [u64; 4], days: u64) -> Outcome {
    let (mut m, ticks) = start(p);
    let lps = [LP, LPB, LPC, LPD];
    let shares0: Vec<u64> = lps.iter().map(|a| m.eq[*a]).collect();
    let wallet0: Vec<i128> = lps.iter().map(|a| (m.wallet[*a][0] + m.wallet[*a][1]) as i128).collect();
    let mut out = format!("\n{label}\n  | day | relay quote | shares pending | left that day (shares) | paid per share that day | quote debt | debt / relay | rate % | covered that day | maker's cancel today would cost (share of each order) |\n  |---|---|---|---|---|---|---|---|---|---|\n");
    let show = [0u64, 1, 2, 5, 10, 15, 20, 30, 45, 60, 90, 120, 130];
    let mut covers = String::new();
    let mut covered_days = vec![];
    let (mut cov_debt, mut cov_above, mut limit_debt) = (0u64, 0i128, 0u64);
    let mut refused_days = 0;
    let mut cost_rows: Vec<(u64, f64)> = vec![];
    for day in 0..=days {
        let mut left = 0;
        let mut paid = [0u64; 2];
        let mut cov = String::new();
        if day > 0 {
            let spot = m.res;
            let evs = day_step(&mut m, DEP);
            for e in &evs {
                match e {
                    Event::RedeemMoment { left: l, paid: p, .. } => {
                        left += *l;
                        paid = [paid[0] + p[0], paid[1] + p[1]];
                    }
                    Event::Batch(b) => {
                        let c = 1 - b.side;
                        let at_spot = b.bought as i128 * spot[c] as i128 / spot[b.side] as i128;
                        cov_debt += b.bought;
                        cov_above += b.sold as i128 - at_spot;
                        write!(cov, "{} {} ({}) ", b.bought, tok(b.side), b.cause).unwrap();
                        writeln!(covers, "    day {day}: {} {} of debt covered ({}), {} level(s); cost above the spot before the step {}, paid by the covered; short {}.", b.bought, tok(b.side), b.cause, b.levels.len(), b.sold as i128 - at_spot, b.levels.iter().map(|l| l.shortfall).sum::<u64>()).unwrap();
                        covered_days.push(day);
                    }
                    Event::LimitCover { debt, .. } => limit_debt += debt,
                    _ => {}
                }
            }
        }
        for (i, a) in lps.iter().enumerate() {
            if requests[i] == day {
                let all = m.eq[*a];
                run(&mut m, Action::RequestRedeem { acct: *a, shares: all });
            }
        }
        match case {
            Case::Repay if day > 0 && day % 3 == 0 => {
                for (a, d) in [(ALICE, QUOTE), (BOB, QUOTE), (CAROL, QUOTE), (DAVE, BASE)] {
                    let _ = m.apply(&Action::Repay { acct: a, debt: d, ppm: 150_000 });
                }
            }
            Case::Equity if day > 0 && day % 4 == 0 => {
                run(&mut m, Action::AddEquity { acct: DEP, shares: 6_000_000 });
            }
            _ => {}
        }
        let costs = cancel_costs(&m, &ticks);
        refused_days += u64::from(costs.iter().any(|c| c.is_none()));
        for c in costs.iter().flatten() {
            cost_rows.push((day, *c));
        }
        let cost_text = if costs.is_empty() { "no orders left".to_string() } else { costs.iter().map(|c| c.map_or("REFUSED".into(), |c| format!("{:.4}", c))).collect::<Vec<_>>().join(" / ") };
        if case == Case::Cancel && day == 20 {
            for (i, t) in ticks.iter().enumerate() {
                let hold = if i < 2 { QUOTE } else { BASE };
                let w = m.wallet[MAKER];
                match m.apply(&Action::Cancel { acct: MAKER, hold, tick: *t }) {
                    Ok(()) => {
                        let paid: u64 = m.events.iter().map(|e| if let Event::Batch(b) = e { b.displacer_paid } else { 0 }).sum();
                        let filled: u64 = m.events.iter().map(|e| if let Event::Cancelled { size, refund, .. } = e { size - refund } else { 0 }).sum();
                        writeln!(covers, "    day 20: the maker cancels its {} at tick {t}: {filled} of it was filled by the cover the cancel caused, the maker paid {paid} for the displacement; wallet change {:+} base {:+} quote.", if hold == QUOTE { "bid" } else { "ask" }, m.wallet[MAKER][0] as i128 - w[0] as i128, m.wallet[MAKER][1] as i128 - w[1] as i128).unwrap();
                    }
                    Err(e) if e.0 == "cancel: no such order" => writeln!(covers, "    day 20: the maker's order at tick {t} is gone: earlier covers had filled it whole.").unwrap(),
                    Err(e) => writeln!(covers, "    day 20: the maker's cancel at tick {t} is REFUSED ({}).", e.0).unwrap(),
                }
            }
        }
        if show.contains(&day) || !cov.is_empty() {
            let debt = ceil_atoms(m.debt[QUOTE].sd);
            writeln!(
                out,
                "  | {day} | {} | {} | {left} | {} | {debt} | {:.3} | {:.1} | {} | {cost_text} |",
                m.res[1],
                m.rq_pending_total(),
                if left > 0 { format!("{:.4}", (paid[0] + paid[1]) as f64 / left as f64) } else { "-".into() },
                debt as f64 / m.res[1] as f64,
                apr(m.debt[QUOTE].rate),
                if cov.is_empty() { "-".to_string() } else { cov }
            )
            .unwrap();
        }
    }
    out.push_str(&covers);
    // What each LP has had per share it held at the start: proceeds, plus what is still pending or held at its part of the reserves.
    let mut per_share = [0f64; 4];
    for (i, a) in lps.iter().enumerate() {
        let _ = m.apply(&Action::ClaimRedeemed { acct: *a });
        let got = (m.wallet[*a][0] + m.wallet[*a][1]) as i128 - wallet0[i];
        let still = (m.eq[*a] + m.rq_pending_of(*a)) as i128 * (m.res[0] + m.res[1]) as i128 / m.eq_total as i128;
        per_share[i] = (got + still) as f64 / shares0[i] as f64;
    }
    let still: Vec<String> = [ALICE, BOB, CAROL].iter().map(|a| format!("{} {}", NAMES[*a], debt_of(&m, QUOTE, *a))).collect();
    writeln!(
        out,
        "  After {days} days: relay {} / {}; debt covered in all {cov_debt} (of it because of the debt limit alone {limit_debt}), {cov_above} above spot paid by the covered; quote debt still owed: {}; dave {} base. Per share held at the start (fair value 2.0000): lp {:.4} (asked day {}), lp-b {:.4} (day {}), lp-c {:.4} (day {}), lp-d {:.4} (day {}). Days on which a cancel of the maker's would have been refused: {refused_days}. Interest and fees left outside the curve (relay equity's, paid to no share by this model): {} base, {} quote; losses carried by relay equity: {} / {}.",
        m.res[0],
        m.res[1],
        still.join(", "),
        debt_of(&m, BASE, DAVE),
        per_share[0],
        requests[0],
        per_share[1],
        requests[1],
        per_share[2],
        requests[2],
        per_share[3],
        requests[3],
        (m.fees[0] + m.equity_interest[0]) >> FP,
        (m.fees[1] + m.equity_interest[1]) >> FP,
        m.loss[0] >> FP,
        m.loss[1] >> FP
    )
    .unwrap();
    if case == Case::Cancel || case == Case::Stay {
        // The distribution of the cancel's cost by ten-day spans.
        let mut line = String::from("  The maker's cancel, cost over the order's size, by span of days (least / median / most over the orders and days; refusals apart):");
        for lo in (0..=days).step_by(20) {
            let mut v: Vec<f64> = cost_rows.iter().filter(|(d, _)| *d >= lo && *d < lo + 20).map(|x| x.1).collect();
            if v.is_empty() {
                continue;
            }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            write!(line, " days {lo}-{}: {:.4} / {:.4} / {:.4};", lo + 19, v[0], v[v.len() / 2], v[v.len() - 1]).unwrap();
        }
        out.push_str(&line);
        out.push('\n');
    }
    Outcome { text: out, per_share, covered_days }
}

#[test]
fn a_run_on_the_pool() {
    let d = Params::daily();
    let mut out = String::from("A RUN ON THE POOL. Relay 100,000,000 / 100,000,000 held 25% each by four LPs; quote debt 24,000,000 in three positions (alice at the lowest admitted level, bob 6 levels above, carol 20), dave short 6,000,000 base; the maker rests bids of 10,000,000 at 3 and 10 ticks under the price and an ask of 10,000,000 4 ticks over. One action a day runs the moment. Default switches (debt limit 0.5, the rate only).\n");
    let all = [0u64; 4];
    let stay = pool_run("CASE 1: everyone asks on day 0; borrowers and makers all stay.", d.clone(), Case::Stay, all, 130);
    out.push_str(&stay.text);
    assert!(!stay.covered_days.is_empty(), "positions are covered as the relay thins");
    out.push_str(&pool_run("CASE 1b: the same with the rate held at 5% a year, to show what the thinning relay alone does.", Params { rate_floor: d.rate_initial, rate_ceiling: d.rate_initial, ..d.clone() }, Case::Stay, all, 130).text);
    out.push_str(&pool_run("CASE 2: everyone asks on day 0; every borrower repays 15% of what it owes every third day.", d.clone(), Case::Repay, all, 130).text);
    out.push_str(&pool_run("CASE 3: everyone asks on day 0; the maker cancels all three orders on day 20 (and what a cancel would cost is probed every day).", d.clone(), Case::Cancel, all, 130).text);
    out.push_str(&pool_run("CASE 4: everyone asks on day 0; a depositor adds 6,000,000 shares every fourth day (it first nets the queue).", d.clone(), Case::Equity, all, 130).text);
    // Early or late?
    let stag = pool_run("EARLY OR LATE: the lp asks on day 0, lp-b on day 10, lp-c on day 30, lp-d on day 60; everyone else stays.", d.clone(), Case::Stay, [0, 10, 30, 60], 200);
    out.push_str(&stag.text);
    let stag2 = pool_run("EARLY OR LATE, the same with borrowers repaying.", d.clone(), Case::Repay, [0, 10, 30, 60], 200);
    out.push_str(&stag2.text);
    writeln!(out, "\nRUN INCENTIVE: per share, asked on day 0 / 10 / 30 / 60: borrowers stay {:.4} / {:.4} / {:.4} / {:.4}; borrowers repay {:.4} / {:.4} / {:.4} / {:.4}. Shares still pending are paid at each moment's reserves, so they go on earning what covers leave in the relay and go on carrying its losses; requests made the same day are paid alike whatever their size.", stag.per_share[0], stag.per_share[1], stag.per_share[2], stag.per_share[3], stag2.per_share[0], stag2.per_share[1], stag2.per_share[2], stag2.per_share[3]).unwrap();
    // The same run under the forms of the debt limit and the older rule.
    out.push_str("\nTHE SAME RUN (case 1) UNDER OTHER SETTINGS.\n");
    for name in ["no-debt-limit", "limit-cover", "limit-cuts-redemption", "redeem-keeps-creation", "limit-rate-no-ceiling"] {
        out.push_str(&pool_run(&format!("CASE 1 under {name}."), setting(name).unwrap(), Case::Stay, all, 130).text);
    }
    out.push_str("\nCASE 1 FOR EACH DEBT LIMIT f: what is covered, when, and how much of it because of the limit alone (the covered pay their own cover). The longs owe 8,000,000 each, or a third of 96% of the limit where that is less (f = 0.1: 3,200,000 each).\n");
    for f in [100_000u64, 250_000, 500_000, 1_000_000, 2_000_000] {
        for name in ["redemption-daily-moment", "limit-cover", "limit-cuts-redemption"] {
            let o = pool_run("", Params { debt_limit_ppm: f, ..setting(name).unwrap() }, Case::Stay, all, 130);
            writeln!(out, "  f = {}, {}:", f as f64 / 1e6, match name { "redemption-daily-moment" => "the rate only", "limit-cover" => "cover down to the limit", _ => "the redemption cut back" }).unwrap();
            for l in o.text.lines().filter(|l| l.starts_with("    day") || l.starts_with("  After")) {
                let l = l.split(" Per share").next().unwrap();
                writeln!(out, "  {l}").unwrap();
            }
        }
    }
    save("redemption-run.txt", &out);
}

/// The run incentive under the continuous rule: pro rata per slice against strict first-come order.
#[test]
fn a_run_on_the_pool_continuous_pro_rata_against_first_come() {
    let mut out = String::from("A RUN ON THE POOL UNDER CONTINUOUS REDEMPTION (rules r3 otherwise): 5% of the shares per 24 hours, a payout every 600 s. Same start as redemption-run.txt. PRO RATA: every pending request is filled by the same fraction in each slice. FIRST-COME: the oldest request is paid whole before the next gets anything.\n");
    let mut rows = String::from("\nRUN INCENTIVE, per share held at the start (fair value 2.0000), and the day each LP's last share left:\n  | order | case | lp (asks day 0) | lp-b (day 10) | lp-c (day 30) | lp-d (day 60) |\n  |---|---|---|---|---|---|\n");
    for name in ["r3-default", "redeem-fifo"] {
        let p = setting(name).unwrap();
        let all = [0u64; 4];
        let o = pool_run(&format!("{name}, CASE 1: everyone asks on day 0 (in the order lp, lp-b, lp-c, lp-d); borrowers and makers stay."), p.clone(), Case::Stay, all, 130);
        out.push_str(&o.text);
        writeln!(rows, "  | {name} | all ask on day 0, in that order; borrowers stay | {:.4} | {:.4} | {:.4} | {:.4} |", o.per_share[0], o.per_share[1], o.per_share[2], o.per_share[3]).unwrap();
        for (case, label) in [(Case::Stay, "borrowers stay"), (Case::Repay, "borrowers repay")] {
            let o = pool_run(&format!("{name}, EARLY OR LATE, {label}: the lp asks on day 0, lp-b on day 10, lp-c on day 30, lp-d on day 60."), p.clone(), case, [0, 10, 30, 60], 200);
            out.push_str(&o.text);
            writeln!(rows, "  | {name} | asked on day 0 / 10 / 30 / 60; {label} | {:.4} | {:.4} | {:.4} | {:.4} |", o.per_share[0], o.per_share[1], o.per_share[2], o.per_share[3]).unwrap();
        }
    }
    out.push_str(&rows);
    save("redemption-continuous-run.txt", &out);
}
