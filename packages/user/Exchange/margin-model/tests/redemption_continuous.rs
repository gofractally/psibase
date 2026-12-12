//! Continuous redemption (rules r4, third dated section): the limit is a
//! rate, 5% of the pool's shares per 24 hours, paid by the first action of
//! a block in proportion to the time since the last payout. Measured here
//! against the daily moment's figures of findings/redemption-moment*.txt:
//! the cover caused by thinning and who trades behind it, fake demand, a
//! held push while the queue is paid, one gap against many steps, a payout
//! every block against every 60, and first-come order against pro rata.
//! Values at 1 quote per base (the price nobody outside has moved).
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::sim;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;

const LP: Acct = 0;
const RED: Acct = 1;
const MAL: Acct = 2;
const ANN: Acct = 3;
const ARB: Acct = 4;
const DAY: u64 = 86_400;
const NAMES: [&str; 5] = ["lp", "redeemer", "mallory", "ann", "arb"];

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
fn worth(m: &Market, a: Acct) -> i128 {
    let mut w = m.wallet[a][0] as i128 + m.wallet[a][1] as i128;
    let due = m.rq_view(a).1;
    w += due[0] as i128 + due[1] as i128;
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        if let Some(p) = m.debt[h].pos[a] {
            w += m.locked_for(p.units, p.level) as i128 - ceil_atoms(muldiv_ceil(p.units, m.debt[h].sd, m.debt[h].shares)) as i128;
        }
    }
    let shares = (m.eq[a] + m.rq_pending_of(a)) as i128;
    w + shares * (m.res[0] as i128 + m.res[1] as i128) / m.eq_total as i128
}
fn market(p: Params) -> Market {
    Market::genesis(p, &NAMES, &[[400_000_000_000; 2]; 5], LP, 100_000_000, 100_000_000)
}
fn block(m: &mut Market, dt: u64, who: Acct) {
    run(m, Action::NewBlock { dt });
    run(m, Action::Poke { acct: who });
}
fn left_of(m: &Market) -> (u64, [u64; 2]) {
    m.events.iter().find_map(|e| if let Event::RedeemMoment { left, paid, .. } = e { Some((*left, *paid)) } else { None }).unwrap_or((0, [0, 0]))
}

// ------------------------------------------------------------ one gap against many steps

#[test]
fn one_gap_equals_many_steps_for_the_slices() {
    let mut out = String::from("CONTINUOUS REDEMPTION: ONE GAP AGAINST MANY STEPS. Relay 100,000,000 / 100,000,000 (100,000,000 shares); the redeemer has 50,000,000 shares pending. The rate is 5% of ALL shares as they stand per 86,400 s: 57.87 shares a second at the start.\n");
    let start = |p: Params| {
        let mut m = market(p);
        run(&mut m, Action::TransferShares { acct: LP, to: RED, shares: 50_000_000 });
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        m
    };
    let d = setting("r3-default").unwrap();
    out.push_str("\n1. A gap no longer than the bound (600 s), as one block and cut into blocks:\n  | the 600 s as | shares left | paid base | paid quote | redeemer can claim (base) | remainder nobody can claim (base) |\n  |---|---|---|---|---|---|\n");
    let mut lefts = vec![];
    for (label, n) in [("one block of 600 s", 1u64), ("10 blocks of 60 s", 10), ("600 blocks of 1 s", 600)] {
        let mut m = start(d.clone());
        let (mut left, mut paid) = (0, [0u64; 2]);
        for _ in 0..n {
            block(&mut m, 600 / n, ANN);
            let (l, p) = left_of(&m);
            left += l;
            paid = [paid[0] + p[0], paid[1] + p[1]];
        }
        let due = m.rq_view(RED).1;
        writeln!(out, "  | {label} | {left} | {} | {} | {} | {} |", paid[0], paid[1], due[0], m.rq.held[0] - due[0]).unwrap();
        lefts.push(left);
    }
    // 600 s at 5% a day of 100,000,000 is 34,722.2 shares. Whole shares only, and the fraction is carried as time.
    assert!(lefts.iter().all(|l| (34_700..=34_723).contains(l)), "{lefts:?}");
    assert!(lefts.iter().max().unwrap() - lefts.iter().min().unwrap() <= 12, "one gap and its steps agree to the compounding of 600 s: {lefts:?}");
    out.push_str("  The steps differ from the one gap only by compounding (each slice is 5% a day of the shares that are left) and by whole shares: the fraction of a share a slice cannot pay is carried to the next payout, not dropped.\n");

    out.push_str("\n2. A gap LONGER than the bound: nobody acts for a while, then one action.\n  | quiet gap | shares left by the one action | what the gap's whole time would have paid | lost to the queue |\n  |---|---|---|---|\n");
    for gap in [600u64, 3_600, 86_400, 30 * 86_400] {
        let mut m = start(d.clone());
        block(&mut m, gap, ANN);
        let (l, _) = left_of(&m);
        let whole = (100_000_000u128 * 50_000 * gap as u128 / (1_000_000 * 86_400)).min(50_000_000) as u64;
        writeln!(out, "  | {gap} s | {l} | {whole} | {} |", whole - l).unwrap();
        assert!(l <= 34_723, "a quiet gap cannot make a lump: {l}");
    }
    out.push_str("  THE BOUND: 600 s (10 minutes). Chosen so that the largest single payout is 0.035% of the pool: the size of a small trade, too small for a cover it causes to be worth waiting for. Time beyond it is lost to the queue (the queue is slower on a chain nobody uses), never paid later: paying it later would be the lump again.\n");

    out.push_str("\n3. A whole day by cadence (an action in every block that pays):\n  | a payout every | shares left in 24 h | of the pool | generations of the index | remainder nobody can claim (base / quote atoms) |\n  |---|---|---|---|---|\n");
    for (label, name, dt) in [("block (1 s)", "r3-default", 1u64), ("60 blocks (redeem-slice-60), blocks of 1 s", "redeem-slice-60", 1), ("60 s, blocks of 60 s", "r3-default", 60), ("600 s, blocks of 600 s", "r3-default", 600)] {
        let mut m = start(setting(name).unwrap());
        let mut left = 0;
        let mut payouts = 0;
        for _ in 0..DAY / dt {
            m.apply(&Action::NewBlock { dt }).unwrap();
            m.apply(&Action::Poke { acct: ANN }).unwrap();
            let l = left_of(&m).0;
            left += l;
            payouts += u64::from(l > 0);
        }
        invariants(&m).unwrap();
        let due = m.rq_view(RED).1;
        writeln!(out, "  | {label} | {left} ({payouts} payouts) | {:.4}% | {} | {} / {} |", left as f64 / 1e6, m.rq.gen, m.rq.held[0] - due[0], m.rq.held[1] - due[1]).unwrap();
        assert!((4_870_000..=4_880_000).contains(&left), "{label}: {left}");
    }
    out.push_str("  5% a day of the shares AS THEY STAND compounds: 1 - e^-0.05 = 4.877% of the opening shares leave in the first 24 hours, not 5.000%. Every cadence gives that to within a few shares.\n  ROWS: a payout writes the pending pool (shares, units, index), the curve (two reserves, K) and the share total: 3 rows, no account's. Every block: 3 row writes in every block that has an action while a queue stands. Every 60 blocks: the same 3 rows in one block of 60.\n  ROUNDING: the index is proceeds per unit, floor, so each payout leaves under one atom per token unclaimable; it stays in the named account 'pending pool remainder' (relay equity's). A day of every-block payouts leaves the figures in the last column.\n");
    save("redemption-continuous-gaps.txt", &out);
}

// ------------------------------------------------------------ the cover caused by thinning

/// Alice owes 20,000,000 quote at the lowest admitted level; the LP asks
/// for everything. Blocks of `dt`. With `arb`, an arbitrageur trades to
/// the outside price of 1.0 after every block's first action.
pub fn thinning(label: &str, p: Params, dt: u64, days: u64, arb: bool) -> String {
    let mut m = market(p);
    let mut level = m.min_creation_level(QUOTE).unwrap();
    while m.clone().apply(&Action::Borrow { acct: RED, debt: QUOTE, amount: 20_000_000, level }).is_err() {
        level += m.p.ratio_stride;
    }
    run(&mut m, Action::Borrow { acct: RED, debt: QUOTE, amount: 20_000_000, level });
    let all = m.eq[LP];
    run(&mut m, Action::RequestRedeem { acct: LP, shares: all });
    let w_alice = worth(&m, RED);
    let mut out = format!("\n{label}\n");
    let (mut covers, mut cov_debt, mut cov_above, mut first, mut biggest) = (0u64, 0u64, 0i128, None, 0u64);
    let (mut arb_gain, mut arb_trades, mut best_single) = (0i128, 0u64, 0i128);
    let mut shown = 0;
    for i in 0..days * DAY / dt {
        let before = m.res;
        run(&mut m, Action::NewBlock { dt });
        run(&mut m, Action::Poke { acct: LP });
        let batches: Vec<Batch> = m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect();
        for b in &batches {
            let at_spot = b.bought as i128 * before[0] as i128 / before[1] as i128;
            covers += 1;
            cov_debt += b.bought;
            cov_above += b.sold as i128 - at_spot;
            biggest = biggest.max(b.bought);
            if first.is_none() {
                first = Some((i + 1) * dt);
            }
            if shown < 3 {
                shown += 1;
                writeln!(out, "  at {} s ({:.2} days): {} quote of debt covered ({}{}), {} base sold, {} above the spot before; relay price after {:.4}.", (i + 1) * dt, ((i + 1) * dt) as f64 / DAY as f64, b.bought, b.cause, if b.partial_ppm > 0 { format!(", {:.2}% of the level", b.partial_ppm as f64 / 1e4) } else { String::new() }, b.sold, b.sold as i128 - at_spot, m.res[1] as f64 / m.res[0] as f64).unwrap();
            }
        }
        if !batches.is_empty() || arb {
            if let Some((_, _, gain, t)) = sim::best_arbitrage(&m, ARB, 1 << 32, 0) {
                best_single = best_single.max(gain);
                if arb {
                    m = t;
                    arb_gain += gain;
                    arb_trades += 1;
                } else if !batches.is_empty() {
                    arb_gain += gain; // what the first trade after it would gain; not applied
                }
            }
        }
    }
    let owed = m.debt[QUOTE].pos[RED].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[QUOTE].sd, m.debt[QUOTE].shares)));
    writeln!(
        out,
        "  In {days} days, blocks of {dt} s: {covers} cover(s), {cov_debt} of debt in all, the largest {biggest}; first at {}; {cov_above} above the spot of the block before, paid by alice; she still owes {owed}; her worth {:+}. {}",
        first.map_or("never".into(), |t| format!("{t} s ({:.2} days)", t as f64 / DAY as f64)),
        worth(&m, RED) - w_alice,
        if arb { format!("An arbitrageur trading back to 1.0 after EVERY block's first action made {arb_trades} trades and gained {arb_gain}; its best single trade gained {best_single}.") } else { format!("The first trade after each cover (back to 1.0), summed: {arb_gain}; the best single one {best_single}.") }
    )
    .unwrap();
    out
}

#[test]
fn covers_caused_by_thinning_and_who_trades_behind_them() {
    let mut out = String::from("COVERS CAUSED BY THE POOL THINNING, CONTINUOUS REDEMPTION. Relay 100,000,000 / 100,000,000, no orders; alice owes 20,000,000 quote at the lowest admitted level; the LP asks for everything. Under the daily moment (redemption-moment-covers.txt) the first moment covered her whole: 20,002,740 of debt for 25,029,287 base, 5,026,547 above spot, and the first trade after that PUBLIC moment gained 4,732,465.\n");
    let d = setting("r3-default").unwrap();
    out.push_str(&thinning("A. r3-default (a level is covered WHOLE), blocks of 60 s, nobody trading behind.", d.clone(), 60, 3, false));
    out.push_str(&thinning("B. The same with an arbitrageur after every block.", d.clone(), 60, 3, true));
    out.push_str(&thinning("C. r3 rules with partial liquidation ON (setting partial, continuous).", Params { partial_cover: true, ..d.clone() }, 60, 3, false));
    out.push_str(&thinning("D. A payout every 60 blocks (redeem-slice-60), blocks of 1 s, one day.", setting("redeem-slice-60").unwrap(), 1, 1, false).replace("In 1 days", "In 1 day"));
    out.push_str("  READING: under rules r3 a level is still covered whole, so the cover is the same lump and the trade behind it gains the same; what changes is WHEN: the second her level reaches the bound, which is not a clock time but can be computed from the state by anyone who knows it. Rules r4's minimum cover is what makes the covers small; the same scenario is run again under the r4 default in findings/r4-redemption.txt.\n");
    save("redemption-continuous-covers.txt", &out);
}

// ------------------------------------------------------------ fake demand

#[test]
fn fake_demand_under_the_continuous_rate() {
    let mut out = String::from("FAKE DEMAND, CONTINUOUS REDEMPTION. Relay 100,000,000 / 100,000,000. Ann wants 2,000,000 shares out (alone: 0.4 days at 5% a day). Mallory holds 50,000,000 shares and asks for all of them. Blocks of 600 s. Daily moment for comparison: ann whole on day 2 (mallory withdraws after a day, having taken out 4,807,692 of each token) or day 15 (mallory stays, 49,999,999 of each).\n  | order | mallory | ann paid after 1 day (base) | 7 days | days until ann is paid whole | mallory has taken out by then (base, as much quote) |\n  |---|---|---|---|---|---|\n");
    for (name, plan) in [("r3-default", "not there"), ("r3-default", "asks first, withdraws after 1 day"), ("r3-default", "asks first and stays"), ("r3-default", "asks and withdraws in turn, an hour each"), ("redeem-fifo", "asks BEFORE ann and stays"), ("redeem-fifo", "asks AFTER ann and stays"), ("redeem-fifo", "asks before ann, withdraws after 1 day")] {
        let mut m = market(setting(name).unwrap());
        run(&mut m, Action::TransferShares { acct: LP, to: MAL, shares: 50_000_000 });
        run(&mut m, Action::TransferShares { acct: LP, to: ANN, shares: 2_000_000 });
        let w0 = worth_out(&m, MAL);
        let a0 = worth_out(&m, ANN);
        let there = plan != "not there";
        if there && !plan.contains("AFTER") {
            run(&mut m, Action::RequestRedeem { acct: MAL, shares: 50_000_000 });
        }
        run(&mut m, Action::RequestRedeem { acct: ANN, shares: 2_000_000 });
        if plan.contains("AFTER") {
            run(&mut m, Action::RequestRedeem { acct: MAL, shares: 50_000_000 });
        }
        let (mut d1, mut d7, mut whole, mut mal_out) = (0, 0, None, 0);
        for i in 1..=60 * 144u64 {
            block(&mut m, 600, LP);
            if plan.contains("withdraws after 1 day") && i == 144 {
                let _ = m.apply(&Action::CancelRedeem { acct: MAL });
            }
            if plan.contains("in turn") && i % 6 == 0 {
                if (i / 6) % 2 == 1 {
                    let _ = m.apply(&Action::CancelRedeem { acct: MAL });
                } else {
                    let all = m.eq[MAL];
                    let _ = m.apply(&Action::RequestRedeem { acct: MAL, shares: all });
                }
            }
            if i == 144 {
                d1 = worth_out(&m, ANN) - a0;
            }
            if i == 7 * 144 {
                d7 = worth_out(&m, ANN) - a0;
            }
            if whole.is_none() && m.rq_pending_of(ANN) == 0 {
                whole = Some(i as f64 / 144.0);
                mal_out = worth_out(&m, MAL) - w0;
            }
        }
        writeln!(out, "  | {name} | {plan} | {d1} | {d7} | {} | {mal_out} |", whole.map_or("more than 60".into(), |d| format!("{d:.2}"))).unwrap();
    }
    out.push_str("  There is no moment to aim at and no cutoff. Under PRO RATA a faker is filled like everyone while it stands: it delays ann only by really leaving, at the same rate as under the daily rule (to hold her 15 days it must take out its whole stake). Asking and withdrawing in turn delays her only for the hours it stands. Under FIRST-COME the order of asking is everything: a large request made a second before ann's holds her until it is paid WHOLE (it must still really leave), and one made a second after costs her nothing. That is the reason to ask early 'just in case'.\n");
    save("redemption-continuous-fake-demand.txt", &out);
}
/// Base an account has received from redemption: wallet and what it can claim.
fn worth_out(m: &Market, a: Acct) -> u64 {
    m.wallet[a][0] + m.rq_view(a).1[0]
}

// ------------------------------------------------------------ a held push while the queue is paid

#[test]
fn holding_a_pushed_price_while_the_queue_is_paid() {
    let mut out = String::from("A PUSHED PRICE WHILE THE QUEUE IS PAID, CONTINUOUS REDEMPTION. Relay 100,000,000 / 100,000,000; the redeemer has 50,000,000 shares pending; the lp (49,999,000) stays. The pusher sells 41,500,000 quote (spot 1.0 to 2.0), holds it for 24 hours and sells back. Differences against the same day with no push, at 1 quote per base. Daily moment for comparison (a push one second before the moment): outsider -676,904, redeemer +607,531.\n  | payout every | who pushes | arbitrageur | pusher | redeemer | lp who stays | arbitrageur | pusher per block held |\n  |---|---|---|---|---|---|---|---|\n");
    for (name, dt, blocks) in [("r3-default", 600u64, 144u64), ("redeem-slice-60", 60, 1440)] {
        let scene = |pusher: Option<Acct>, arb: bool| -> [i128; 5] {
            let mut m = market(setting(name).unwrap());
            run(&mut m, Action::TransferShares { acct: LP, to: RED, shares: 50_000_000 });
            run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
            let w0: Vec<i128> = (0..5).map(|a| worth(&m, a)).collect();
            // The amount of quote that takes spot to 2.0 from where it stands.
            let to_two = |m: &Market| -> u64 {
                let (mut lo, mut hi) = (0u64, 80_000_000u64);
                while lo + 1 < hi {
                    let mid = lo + (hi - lo) / 2;
                    let mut c = m.clone();
                    let ok = c.apply(&Action::Trade { acct: MAL, sell: QUOTE, amount: mid, min_out: 0 }).is_ok();
                    if ok && c.res[1] as u128 >= 2 * c.res[0] as u128 { hi = mid } else { lo = mid }
                }
                hi
            };
            for _ in 0..blocks {
                if let Some(a) = pusher {
                    // The last action of the block: the payout of the next block's first action sees this price.
                    if (m.res[1] as u128) < 2 * m.res[0] as u128 {
                        let amount = to_two(&m);
                        run(&mut m, Action::Trade { acct: a, sell: QUOTE, amount, min_out: 0 });
                    }
                }
                run(&mut m, Action::NewBlock { dt });
                if arb {
                    if sim::arbitrage(&mut m, ARB, 1 << 32, 0).is_none() {
                        run(&mut m, Action::Poke { acct: ARB });
                    }
                } else {
                    run(&mut m, Action::Poke { acct: ANN });
                }
            }
            if let Some(a) = pusher {
                // Back to 1.0.
                let (mut lo, mut hi) = (0u64, m.wallet[a][0].min(200_000_000));
                while lo + 1 < hi {
                    let mid = lo + (hi - lo) / 2;
                    let mut c = m.clone();
                    let ok = c.apply(&Action::Trade { acct: a, sell: BASE, amount: mid, min_out: 0 }).is_ok();
                    if !ok || c.res[1] < c.res[0] { hi = mid } else { lo = mid }
                }
                if lo > 1 && m.res[1] > m.res[0] {
                    run(&mut m, Action::Trade { acct: a, sell: BASE, amount: lo, min_out: 0 });
                }
            }
            let w: Vec<i128> = (0..5).map(|a| worth(&m, a) - w0[a]).collect();
            [w[0], w[1], w[2], w[3], w[4]]
        };
        let base = scene(None, false);
        for (label, who, arb) in [("an outsider", MAL, false), ("the redeemer itself", RED, false), ("an outsider", MAL, true), ("the redeemer itself", RED, true)] {
            let w = scene(Some(who), arb);
            let d = |a: Acct| w[a] - base[a];
            let cell = |a: Acct| if a == who { "(the pusher)".to_string() } else { format!("{:+}", d(a)) };
            writeln!(out, "  | {dt} s ({name}) | {label} | {} | {:+} | {} | {:+} | {:+} | {:+} |", if arb { "after every block's payout" } else { "none" }, d(who), cell(RED), d(LP), d(ARB), d(who) / blocks as i128).unwrap();
            assert!(d(who) < 0, "{name}, {label}, arb {arb}: holding a pushed price must not pay the pusher: {}", d(who));
        }
    }
    out.push_str("  A payout is made in both reserves at the ratio of the block before. A bundle taken at a pushed ratio is worth more at the true price, and the pusher pays it when it trades back, as at the daily moment; with the push held all day the whole day's 4.9% is paid at the pushed ratio, so the transfer is the daily figure, no larger. An arbitrageur does not protect the pool here: the payout is made by the block's FIRST action, before that action's own trade, so it sees the price the last action of the block before left. The arbitrageur takes the push back every block and the pusher pays that too. Nobody gains by pushing; a redeemer who pushes gets its own money back less the fees and the arbitrage.\n  A deposit that nets pending shares is one action at the share value of that moment, as before: redemption-moment.txt, section 2 (the depositor who pushes first overpays).\n");
    save("redemption-continuous-push.txt", &out);
}

/// The same thinning under the rules r4 default: minimum cover, the lock, the relay's discipline.
#[test]
fn covers_caused_by_thinning_under_rules_r4() {
    let mut out = String::from("COVERS CAUSED BY THE POOL THINNING UNDER RULES r4 (default). Same scenario as redemption-continuous-covers.txt: relay 100,000,000 / 100,000,000, no orders; alice owes 20,000,000 quote at the lowest level she is admitted at; the LP asks for everything. Rules r3, daily moment: one cover of 20,002,740, 5,026,547 above spot, the first trade after the public moment gained 4,732,465. Rules r3, continuous: the same lump at 35,280 s, the trade behind it gained 5,109,998.\n");
    let d = Params::default();
    out.push_str(&thinning("A. r4 default, blocks of 60 s, nobody trading behind.", d.clone(), 60, 3, false));
    out.push_str(&thinning("B. The same with an arbitrageur after every block's first action.", d.clone(), 60, 3, true));
    out.push_str(&thinning("C. r4 with whole-level covers (setting r4-whole-level), an arbitrageur after every block.", setting("r4-whole-level").unwrap(), 60, 3, true));
    out.push_str(&thinning("D. r4 default, a payout every block of 1 s, one day, an arbitrageur after every block.", d.clone(), 1, 1, true).replace("In 1 days", "In 1 day"));
    out.push_str("  READING: the lump is gone. Each payout thins the relay a little, her line reaches the edge, and the least cover that brings her back inside is made, never less than the least order (10,000). The trade behind each one is small, and no chase lets it fall to the taker only as the reversal side decays; an arbitrageur sitting behind every block gains the figure above.\n");
    save("r4-redemption.txt", &out);
}
