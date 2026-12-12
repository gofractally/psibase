//! The tiny-relay attack of the cross-check (notes/exchange-model-crosscheck.md
//! section 1) under the 5%-a-day redemption limit and under the debt limit.
//!
//! Start: relay 100,000,000 / 100,000,000; carol rests a bid of 60,000,000
//! quote at tick -12; mallory borrows 40,000,000 quote (or as much as the
//! debt limit admits) at the lowest admitted level; the LP asks for all
//! its shares. Each day one action runs the day's moment. On every day the
//! attack is tried on a copy: mallory's second account sells quote into the
//! relay (every size of a grid), then carol cancels her bid; mallory is
//! displaced at the moved spot and carol pays the rest.
//!
//! Everything is valued at the price nobody outside has moved: 1 quote per base.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;

const LP: Acct = 0;
const MALLORY: Acct = 1;
const CAROL: Acct = 2;
const M2: Acct = 3;
const DAY: u64 = 86_400;
const BID: i32 = -12;

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
/// Everything an account has, per token, at 1 quote per base.
fn worth(m: &Market, a: Acct) -> i128 {
    let mut w = [m.wallet[a][0] as i128, m.wallet[a][1] as i128];
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w[h] += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        w[h] += (m.claims[a][h] >> FP) as i128;
        if let Some(p) = m.debt[h].pos[a] {
            w[1 - h] += m.locked_for(p.units, p.level) as i128;
            w[h] -= ceil_atoms(muldiv_ceil(p.units, m.debt[h].sd, m.debt[h].shares)) as i128;
        }
    }
    let due = m.rq_view(a).1;
    w[0] + w[1] + due[0] as i128 + due[1] as i128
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
fn spot(m: &Market) -> f64 {
    m.res[1] as f64 / m.res[0] as f64
}
fn apr(rate: u128) -> f64 {
    rate as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0
}

/// What it costs the second account to move spot by `times`, at 1 quote per base. None: its wallet cannot.
fn cost_to_move(m: &Market, times: f64) -> Option<i128> {
    let s0 = spot(m);
    let reaches = |a: u64| -> Option<Market> {
        let mut c = m.clone();
        c.apply(&Action::Trade { acct: M2, sell: QUOTE, amount: a, min_out: 0 }).ok()?;
        if spot(&c) >= s0 * times { Some(c) } else { None }
    };
    let (mut lo, mut hi) = (0u64, m.wallet[M2][QUOTE].min(MAX - m.res[1] - 1));
    reaches(hi)?;
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if reaches(mid).is_some() { hi = mid } else { lo = mid }
    }
    Some(worth(m, M2) - worth(&reaches(hi).unwrap(), M2))
}

struct Try {
    push: u64,
    spot: f64,
    attacker: i128,
    carol: i128,
    refused: bool,
}
/// The attack on a copy of `m`: the best push for the attacker.
fn attack(m: &Market, own_bid: bool) -> Option<Try> {
    let mut s = m.clone();
    s.debt[QUOTE].pos[MALLORY]?;
    if own_bid && s.order_size(M2, QUOTE, BID - 1).is_some() && s.apply(&Action::Cancel { acct: M2, hold: QUOTE, tick: BID - 1 }).is_err() {
        return None;
    }
    s.debt[QUOTE].pos[MALLORY]?;
    let before = (worth(m, MALLORY) + worth(m, M2), worth(m, CAROL));
    let mut best: Option<Try> = None;
    let mut pushes = vec![0u64];
    let mut a = (s.res[1] / 64).max(1) as f64;
    let top = s.wallet[M2][QUOTE].min(MAX - s.res[1] - 1) as f64;
    while a < top {
        pushes.push(a as u64);
        a *= 1.12;
    }
    for push in pushes {
        let mut c = s.clone();
        if push > 0 && c.apply(&Action::Trade { acct: M2, sell: QUOTE, amount: push, min_out: 0 }).is_err() {
            continue;
        }
        let sp = spot(&c);
        let refused = c.apply(&Action::Cancel { acct: CAROL, hold: QUOTE, tick: BID }).is_err();
        if refused {
            continue;
        }
        invariants(&c).unwrap();
        let t = Try { push, spot: sp, attacker: worth(&c, MALLORY) + worth(&c, M2) - before.0, carol: worth(&c, CAROL) - before.1, refused };
        if best.as_ref().map_or(true, |b| t.attacker > b.attacker) {
            best = Some(t);
        }
    }
    best
}

struct Row {
    day: u64,
    text: String,
    gain: i128,
    net: i128,
}

/// One run of `days` days. `own`: quote the attacker's second account rests one tick under carol's bid during the wait.
fn table(label: &str, p: Params, days: u64, own: u64, show: &[u64]) -> (String, Vec<Row>) {
    let w = [[100_000_000_000u64; 2]; 4];
    let mut m = Market::genesis(p.clone(), &["lp", "mallory", "carol", "mallory2"], &w, LP, 100_000_000, 100_000_000);
    run(&mut m, Action::Post { acct: CAROL, hold: QUOTE, tick: BID, amount: 60_000_000 });
    if own > 0 {
        run(&mut m, Action::Post { acct: M2, hold: QUOTE, tick: BID - 1, amount: own });
    }
    let amount = m.debt_limit(QUOTE).map_or(40_000_000, |l| l.min(40_000_000));
    let mut level = m.min_creation_level(QUOTE).unwrap();
    while m.clone().apply(&Action::Borrow { acct: MALLORY, debt: QUOTE, amount, level }).is_err() {
        level += m.p.ratio_stride;
    }
    run(&mut m, Action::Borrow { acct: MALLORY, debt: QUOTE, amount, level });
    let all = m.eq[LP];
    run(&mut m, Action::RequestRedeem { acct: LP, shares: all });
    let start = (worth(&m, MALLORY) + worth(&m, M2), worth(&m, CAROL));
    let mut out = format!("\n{label}\n  mallory borrows {amount} quote at ratio level {level} ({:.4} base per quote); the LP asks for all {all} shares{}.\n", m.price(level) as f64 / PRICE_ONE as f64, if own > 0 { format!("; mallory's second account rests {own} quote one tick under carol's bid, to be paid most of the band's interest, and cancels it before the attack") } else { String::new() });
    writeln!(out, "  | day | relay quote | quote debt | debt / relay | rate % a year | cost to move spot 2x / 10x / 100x | best push | spot after | attack alone: attacker | carol | attacker since day 0, interest paid included |").unwrap();
    writeln!(out, "  |---|---|---|---|---|---|---|---|---|---|---|").unwrap();
    let mut rows = vec![];
    let (mut first_gain, mut first_net, mut gone) = (None, None, None);
    let mut best_net: (i128, u64) = (i128::MIN, 0);
    for day in 0..=days {
        if day > 0 {
            let evs = day_step(&mut m, LP);
            for e in &evs {
                if let Event::Batch(b) = e {
                    if gone.is_none() {
                        gone = Some((day, b.cause, evs.iter().any(|e| matches!(e, Event::LimitCover { .. })) || evs.iter().any(|e| matches!(e, Event::VirtualLiquidation { .. }))));
                        let limit = evs.iter().any(|e| matches!(e, Event::LimitCover { .. }));
                        writeln!(out, "  day {day}: mallory's position is covered at the time step ({}): {} quote of debt bought for {} base, at her own cost; her collateral was {}.", if limit { "the debt limit alone" } else if b.cause == "interest" { "interest carried it to the maintenance bound" } else { b.cause }, b.bought, b.sold, b.levels[0].collateral).unwrap();
                    }
                }
            }
        }
        let debt = ceil_atoms(m.debt[QUOTE].sd);
        let t = attack(&m, own > 0);
        let since = |t: &Try| worth(&m, MALLORY) + worth(&m, M2) + t.attacker - start.0;
        let (gain, net) = t.as_ref().map_or((0, worth(&m, MALLORY) + worth(&m, M2) - start.0), |t| (t.attacker, since(t)));
        if gain > 0 && first_gain.is_none() {
            first_gain = Some(day);
        }
        if net > 0 && first_net.is_none() {
            first_net = Some(day);
        }
        if net > best_net.0 && t.is_some() {
            best_net = (net, day);
        }
        let cost = |x: f64| cost_to_move(&m, x).map_or("-".into(), |c| c.to_string());
        let text = format!(
            "  | {day} | {} | {debt} | {:.3} | {:.1} | {} / {} / {} | {} | {} | {} | {} | {net:+} |",
            m.res[1],
            debt as f64 / m.res[1] as f64,
            apr(m.debt[QUOTE].rate),
            cost(2.0),
            cost(10.0),
            cost(100.0),
            t.as_ref().map_or("-".into(), |t| t.push.to_string()),
            t.as_ref().map_or("-".into(), |t| format!("{:.2}", t.spot)),
            t.as_ref().map_or("no position".into(), |t| format!("{:+}", t.attacker)),
            t.as_ref().map_or("-".into(), |t| format!("{:+}{}", t.carol, if t.refused { " (refused)" } else { "" })),
        );
        rows.push(Row { day, text, gain, net });
    }
    for r in &rows {
        if show.contains(&r.day) || Some(r.day) == first_gain || Some(r.day) == first_net || r.day == best_net.1 {
            writeln!(out, "{}", r.text).unwrap();
        }
    }
    writeln!(
        out,
        "  first day the attack step itself gains: {}; first day it gains after the interest mallory has paid since day 0: {}; best day: {} ({:+}); carol's worth at the end against day 0, no attack: {:+}.",
        first_gain.map_or("never".into(), |d| d.to_string()),
        first_net.map_or("never".into(), |d| d.to_string()),
        if best_net.0 > i128::MIN { best_net.1.to_string() } else { "-".into() },
        if best_net.0 > i128::MIN { best_net.0 } else { 0 },
        worth(&m, CAROL) - start.1
    )
    .unwrap();
    (out, rows)
}

const SHOW: [u64; 16] = [0, 1, 5, 10, 15, 20, 25, 30, 40, 60, 90, 120, 150, 180, 210, 230];

#[test]
fn the_tiny_relay_attack_under_the_daily_limit() {
    let mut out = String::from("THE TINY-RELAY ATTACK UNDER THE 5%-A-DAY LIMIT. Values at 1 quote per base. \"attack alone\": the attacker's two accounts and carol, after the push and carol's cancel, against the same day before them. \"since day 0\": the same with the interest mallory paid while waiting.\n");
    let d = Params::daily();
    // The control: the older rule reaches the tiny relay in one day.
    {
        let p = setting("redemption-24h-notice").unwrap();
        let (t, rows) = table("CONTROL, redemption-24h-notice (the former default): the whole request leaves after 24 hours.", p, 2, 0, &[0, 1, 2]);
        out.push_str(&t);
        assert!(rows[1].gain > 30_000_000, "the control reproduces the cross-check's attack");
    }
    // The 5% limit alone.
    let (t, rows) = table("A. THE 5% LIMIT ALONE (no debt limit; the rate moves by utilisation only, as before).", Params { debt_limit_ppm: 0, ..d.clone() }, 230, 0, &SHOW);
    out.push_str(&t);
    let _ = &rows;
    let (t, _) = table("A2. The same, the rate held at its floor (0.5% a year): what the limit does without the rate's help.", Params { debt_limit_ppm: 0, rate_initial: d.rate_floor, rate_ceiling: d.rate_floor, ..d.clone() }, 230, 0, &SHOW);
    out.push_str(&t);
    let (t, _) = table("A3. The 5% limit alone, and the attacker's second account rests 600,000,000 quote in the band while waiting.", Params { debt_limit_ppm: 0, ..d.clone() }, 230, 600_000_000, &SHOW);
    out.push_str(&t);
    // The default: the debt limit at f = 0.5, the rate only.
    let (t, _) = table("B. THE DEFAULT: 5% a day and the debt limit f = 0.5 by the rate only (no forced cover).", d.clone(), 230, 0, &SHOW);
    out.push_str(&t);
    let (t, _) = table("B2. The default, the attacker resting 600,000,000 quote in the band while waiting.", d.clone(), 230, 600_000_000, &SHOW);
    out.push_str(&t);
    let (t, _) = table("B3. The default with no rate ceiling at the limit.", setting("limit-rate-no-ceiling").unwrap(), 230, 600_000_000, &SHOW);
    out.push_str(&t);
    let (t, _) = table("C. The 5% limit with the redemption cut back to what keeps every position at the creation bound of the smaller relay (the note's relay-only floor), no debt limit.", Params { debt_limit_ppm: 0, ..setting("redeem-keeps-creation").unwrap() }, 230, 0, &SHOW);
    out.push_str(&t);
    save("redemption-attack.txt", &out);
}

#[test]
fn the_tiny_relay_attack_under_each_debt_limit() {
    let mut out = String::from("THE TINY-RELAY ATTACK FOR EACH DEBT LIMIT f, in its three forms. Values at 1 quote per base. In every run the attacker's second account rests 600,000,000 quote in the band while waiting (its cheapest way to hold the debt).\n");
    let mut sum = String::from("\nSUMMARY: the attacker's best result since day 0 (interest included), and the day.\n  | f | rate only (default form) | cover down to the limit | redemption cut back | only the relay's own lending counts, rate only |\n  |---|---|---|---|---|\n");
    for f in [100_000u64, 250_000, 500_000, 1_000_000, 2_000_000] {
        let mut line = format!("  | {} |", f as f64 / 1e6);
        for (name, form) in [("redemption-daily-moment", "the rate only"), ("limit-cover", "cover down to the limit at the time step"), ("limit-cuts-redemption", "the redemption cut back"), ("limit-relay-debt-only", "the rate only, and only the relay's own lending counts toward the limit")] {
            let p = Params { debt_limit_ppm: f, ..setting(name).unwrap() };
            let (t, rows) = table(&format!("f = {}: {form}.", f as f64 / 1e6), p, 230, 600_000_000, &[0, 10, 20, 30, 60, 120, 230]);
            out.push_str(&t);
            let best = rows.iter().filter(|r| r.text.contains("| +") || r.gain != 0).max_by_key(|r| r.net);
            match best {
                Some(b) if b.net > 0 => write!(line, " {:+} on day {} |", b.net, b.day).unwrap(),
                Some(b) => write!(line, " never pays (best {:+}, day {}) |", b.net, b.day).unwrap(),
                None => line.push_str(" no attack possible |"),
            }
        }
        sum.push_str(&line);
        sum.push('\n');
    }
    out.push_str(&sum);
    save("redemption-attack-by-limit.txt", &out);
}

/// The same attack with redemption continuous (rules r3 otherwise): the stage-0 default.
#[test]
fn the_tiny_relay_attack_under_continuous_redemption() {
    let mut out = String::from("THE TINY-RELAY ATTACK UNDER CONTINUOUS REDEMPTION (rules r3 otherwise; 5% of the shares per 24 hours, a payout every 600 s). Values at 1 quote per base. Compare redemption-attack.txt, table B (one moment a day).\n");
    let d = setting("r3-default").unwrap();
    let (t, rows) = table("B. r3-default: continuous redemption and the debt limit f = 0.5 by the rate only.", d.clone(), 230, 0, &SHOW);
    out.push_str(&t);
    for day in [1usize, 5, 37] {
        writeln!(out, "  day {day}: attack alone {:+}, since day 0 {:+}", rows[day].gain, rows[day].net).unwrap();
    }
    let (t, _) = table("B2. r3-default, the attacker resting 600,000,000 quote in the band while waiting.", d.clone(), 230, 600_000_000, &SHOW);
    out.push_str(&t);
    let (t, _) = table("FIRST-COME order (redeem-fifo): the same.", setting("redeem-fifo").unwrap(), 60, 0, &SHOW);
    out.push_str(&t);
    save("redemption-continuous-attack.txt", &out);
}
