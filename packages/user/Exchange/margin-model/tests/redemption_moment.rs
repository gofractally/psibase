//! Does anything pay at the known daily moment? Each scenario is run with
//! and without the manoeuvre and the difference is given per party, at 1
//! quote per base (the price nobody outside has moved). Relay shares are
//! valued at their part of the reserves.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::sim;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;

const LP: Acct = 0; // stays
const RED: Acct = 1; // redeems
const MAL: Acct = 2;
const ANN: Acct = 3;
const DAY: u64 = 86_400;

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
/// Wallet, proceeds due, orders, collateral less debt, and relay shares (free and pending) at their part of the reserves.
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
    let mut m = Market::genesis(p, &["lp", "redeemer", "mallory", "ann"], &[[10_000_000_000; 2]; 4], LP, 100_000_000, 100_000_000);
    run(&mut m, Action::TransferShares { acct: LP, to: RED, shares: 50_000_000 });
    m
}
/// Sell quote until spot is `times` what it was; returns the base bought.
fn push(m: &mut Market, who: Acct, amount: u64) -> u64 {
    let b = m.wallet[who][BASE];
    run(m, Action::Trade { acct: who, sell: QUOTE, amount, min_out: 0 });
    m.wallet[who][BASE] - b
}

#[test]
fn pushing_the_price_before_the_moment_and_back_after() {
    let mut out = String::from("AT THE DAILY MOMENT. Relay 100,000,000 / 100,000,000; the redeemer has asked for 50,000,000 shares, so 5,000,000 leave at the moment; the lp (49,999,000 shares) stays. Differences against the same day without the manoeuvre, at 1 quote per base.\n\n1. A push one second before the moment (41,500,000 quote sold: spot 1.0 to 2.0), sold back right after it.\n  | who pushes | pusher | redeemer | the lp who stays | fees to relay equity |\n  |---|---|---|---|---|\n");
    let scene = |pusher: Option<Acct>, dir: usize| -> (Market, [i128; 4]) {
        let mut m = market(Params::daily());
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        run(&mut m, Action::NewBlock { dt: DAY - 1 });
        let mut got = 0;
        if let Some(a) = pusher {
            let b = m.wallet[a][1 - dir];
            run(&mut m, Action::Trade { acct: a, sell: dir, amount: 41_500_000, min_out: 0 });
            got = m.wallet[a][1 - dir] - b;
        }
        run(&mut m, Action::NewBlock { dt: 1 });
        run(&mut m, Action::Poke { acct: ANN });
        assert!(m.events.iter().any(|e| matches!(e, Event::RedeemMoment { left: 5_000_000, .. })));
        if let Some(a) = pusher {
            // Back to 1.0: sell what restores the ratio (never more than was bought).
            let (mut lo, mut hi) = (0u64, got);
            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                let mut c = m.clone();
                c.apply(&Action::Trade { acct: a, sell: 1 - dir, amount: mid, min_out: 0 }).unwrap();
                let over = if dir == QUOTE { c.res[1] < c.res[0] } else { c.res[0] < c.res[1] };
                if over { hi = mid } else { lo = mid }
            }
            run(&mut m, Action::Trade { acct: a, sell: 1 - dir, amount: lo, min_out: 0 });
        }
        let fees = ((m.fees[0] + m.fees[1]) >> FP) as i128;
        let w = [worth(&m, LP), worth(&m, RED), worth(&m, MAL), fees];
        (m, w)
    };
    let (_, base) = scene(None, QUOTE);
    for (label, who, dir) in [("an outsider, price up", MAL, QUOTE), ("an outsider, price down", MAL, BASE), ("the redeemer itself", RED, QUOTE), ("the lp who stays", LP, QUOTE)] {
        let (_, w) = scene(Some(who), dir);
        let d = [w[0] - base[0], w[1] - base[1], w[2] - base[2], w[3] - base[3]];
        let pusher = d[who];
        let cell = |i: usize| if i == who { "(the pusher)".to_string() } else { format!("{:+}", d[i]) };
        writeln!(out, "  | {label} | {pusher:+} | {} | {} | {:+} |", cell(RED), cell(LP), d[3]).unwrap();
        assert!(pusher < 0, "{label}: pushing before the moment must not pay");
    }
    out.push_str("  The redeemers are paid in both reserves at the moment's ratio. A bundle taken at a pushed ratio is worth MORE at the true price than a fair one (5% of the pool times (a-1)^2/a for a push by a factor a), and the pusher is who pays it, with the fee both ways. Nobody gains by pushing; a redeemer who pushes its own moment gets its own money back less the fees.\n");

    // 2. A deposit that nets at a pushed share value.
    out.push_str("\n2. A depositor nets 5,000,000 pending shares: at the true price, and after pushing spot to 2.0 first (sold back after).\n  | case | depositor | redeemer | lp | fees |\n  |---|---|---|---|---|\n");
    let dep = |pushed: bool| -> [i128; 4] {
        let mut m = market(Params::daily());
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        run(&mut m, Action::NewBlock { dt: 3600 });
        let got = if pushed { push(&mut m, MAL, 41_500_000) } else { 0 };
        run(&mut m, Action::AddEquity { acct: MAL, shares: 5_000_000 });
        assert!(m.events.iter().any(|e| matches!(e, Event::Netted { shares: 5_000_000, .. })));
        if pushed {
            run(&mut m, Action::Trade { acct: MAL, sell: BASE, amount: got, min_out: 0 });
        }
        [worth(&m, LP), worth(&m, RED), worth(&m, MAL), ((m.fees[0] + m.fees[1]) >> FP) as i128]
    };
    let none = {
        let mut m = market(Params::daily());
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        [worth(&m, LP), worth(&m, RED), worth(&m, MAL), 0]
    };
    for (label, w) in [("deposit at the true price", dep(false)), ("deposit at a pushed price", dep(true))] {
        writeln!(out, "  | {label} | {:+} | {:+} | {:+} | {:+} |", w[2] - none[2], w[1] - none[1], w[0] - none[0], w[3] - none[3]).unwrap();
    }
    let (a, b) = (dep(false), dep(true));
    assert!(b[2] < a[2] && b[1] > a[1], "netting at a pushed value costs the depositor and pays the redeemers");
    out.push_str("  The depositor who pushes first overpays for the shares it takes over by the same (a-1)^2/a; the redeemers are paid more. A redeemer cannot be netted out below the fair value.\n");

    // 3. Equity added just before the moment and asked back just after.
    out.push_str("\n3. Equity added one second before the moment and asked back at once (20,000,000 shares by mallory; the redeemer's 50,000,000 are pending).\n");
    {
        let mut m = market(setting("deposit-does-not-net").unwrap());
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        run(&mut m, Action::NewBlock { dt: DAY - 1 });
        let (w_red, w_mal) = (worth(&m, RED), worth(&m, MAL));
        run(&mut m, Action::AddEquity { acct: MAL, shares: 20_000_000 });
        run(&mut m, Action::RequestRedeem { acct: MAL, shares: 20_000_000 });
        run(&mut m, Action::NewBlock { dt: 1 });
        run(&mut m, Action::Poke { acct: ANN });
        let mo = m.events.iter().find_map(|e| if let Event::RedeemMoment { limit, left, .. } = e { Some((*limit, *left)) } else { None }).unwrap();
        writeln!(out, "  Without netting (the depositor chose not to net): the day's limit rises from 5,000,000 to {} shares; the redeemer is paid {} shares' worth where it would have had 5,000,000; mallory {}; worth: redeemer {:+}, mallory {:+}. The redeemer's exit is SLOWED by the fake demand and the added equity leaves again over the next days.", mo.0, m.rq_view(RED).1[0], m.rq_view(MAL).1[0], worth(&m, RED) - w_red, worth(&m, MAL) - w_mal).unwrap();
        let mut m = market(Params::daily());
        run(&mut m, Action::RequestRedeem { acct: RED, shares: 50_000_000 });
        run(&mut m, Action::NewBlock { dt: DAY - 1 });
        run(&mut m, Action::AddEquity { acct: MAL, shares: 20_000_000 });
        run(&mut m, Action::RequestRedeem { acct: MAL, shares: 20_000_000 });
        run(&mut m, Action::NewBlock { dt: 1 });
        run(&mut m, Action::Poke { acct: ANN });
        writeln!(out, "  With netting (the default): the deposit first pays the redeemer 20,000,000 of each token for 20,000,000 of its pending shares, and mallory's own request then stands in the queue beside what is left: by the end of the moment the redeemer has been paid {} of each (alone: 5,000,000) and mallory {}. Nothing is gained; the redeemer leaves faster.", m.rq_view(RED).1[0], m.rq_view(MAL).1[0]).unwrap();
    }

    // 4. Fake demand.
    out.push_str("\n4. Fake demand: ann wants 2,000,000 shares out (2% of the pool: alone she is paid whole at the next moment). Mallory holds 50,000,000 shares and asks for all of them at the same time.\n  | setting | mallory | ann paid after 1 day | 7 days | 14 days | days until ann is paid whole | what mallory has had to take out by then |\n  |---|---|---|---|---|---|---|\n");
    for (name, plan, back) in [("redemption-daily-moment", "asks, withdraws the day after", true), ("redemption-daily-moment", "asks and stays in the queue", false), ("redeem-no-cancel", "asks (cannot withdraw)", false), ("redeem-cutoff-24h", "asks a second before each moment, withdraws after it", true)] {
        let mut m = Market::genesis(setting(name).unwrap(), &["lp", "redeemer", "mallory", "ann"], &[[10_000_000_000; 2]; 4], LP, 100_000_000, 100_000_000);
        run(&mut m, Action::TransferShares { acct: LP, to: MAL, shares: 50_000_000 });
        run(&mut m, Action::TransferShares { acct: LP, to: ANN, shares: 2_000_000 });
        run(&mut m, Action::RequestRedeem { acct: ANN, shares: 2_000_000 });
        let late = plan.contains("second before");
        if !late {
            run(&mut m, Action::RequestRedeem { acct: MAL, shares: 50_000_000 });
        }
        let mut paid = vec![];
        let mut whole = None;
        let mut mal_out = 0;
        let w0 = m.wallet[MAL][0];
        for day in 1..=60u64 {
            if late {
                run(&mut m, Action::NewBlock { dt: DAY - 1 });
                let all = m.eq[MAL];
                let _ = m.apply(&Action::RequestRedeem { acct: MAL, shares: all });
                run(&mut m, Action::NewBlock { dt: 1 });
            } else {
                run(&mut m, Action::NewBlock { dt: DAY });
            }
            run(&mut m, Action::Poke { acct: LP });
            if back {
                let _ = m.apply(&Action::CancelRedeem { acct: MAL });
            }
            let p = m.rq_view(ANN).1[0];
            paid.push(p);
            if m.rq_pending_of(ANN) == 0 && whole.is_none() {
                whole = Some(day);
                mal_out = m.rq_view(MAL).1[0] + m.wallet[MAL][0] - w0;
            }
        }
        writeln!(out, "  | {name} | {plan} | {} | {} | {} | {} | {} base and as much quote |", paid[0], paid[6], paid[13], whole.map_or("more than 60".into(), |d| d.to_string()), mal_out).unwrap();
    }
    out.push_str("  Fake demand delays the others only while the faker really leaves: every day it stays in the queue it is paid out pro rata like everyone. One day of it costs ann one day; to hold her for two weeks mallory must let half its stake go. Putting the money back in nets the queue, which pays ann at once. With a 24-hour cutoff a request made a second before the moment does not take part in it, so it dilutes nobody.\n");
    save("redemption-moment.txt", &out);
}

#[test]
fn a_cover_at_the_known_moment_and_who_takes_its_slippage() {
    let mut out = String::from("COVERS AT THE KNOWN MOMENT. Relay 100,000,000 / 100,000,000, no orders. Alice owes 20,000,000 quote at the lowest admitted level; the LP has asked for everything, so the relay shrinks 5% a day and the bound rises under her.\n");
    let p = Params::daily();
    let mut m = Market::genesis(p, &["lp", "alice", "mallory", "arb"], &[[10_000_000_000; 2]; 4], LP, 100_000_000, 100_000_000);
    let mut level = m.min_creation_level(QUOTE).unwrap();
    while m.clone().apply(&Action::Borrow { acct: 1, debt: QUOTE, amount: 20_000_000, level }).is_err() {
        level += m.p.ratio_stride;
    }
    run(&mut m, Action::Borrow { acct: 1, debt: QUOTE, amount: 20_000_000, level });
    let all = m.eq[LP];
    run(&mut m, Action::RequestRedeem { acct: LP, shares: all });
    for day in 1..=30 {
        run(&mut m, Action::NewBlock { dt: DAY - 1 });
        let before = m.clone();
        run(&mut m, Action::NewBlock { dt: 1 });
        let mut c = m.clone();
        run(&mut c, Action::Poke { acct: LP });
        let Some(b) = c.events.iter().find_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }) else {
            m = c;
            continue;
        };
        let at_spot = b.bought as i128 * before.res[0] as i128 / before.res[1] as i128;
        writeln!(out, "  Day {day}: the moment's step covers her FIRST, against the whole relay, then pays the shares: {} quote of debt bought for {} base ({} at the spot before: the cover cost her {} above spot, fee {} included); the relay's price after it: {:.4} quote per base.", b.bought, b.sold, at_spot, b.sold as i128 - at_spot, b.fee, c.res[1] as f64 / c.res[0] as f64).unwrap();
        // The back-run: whoever trades first after the moment.
        let w = c.wallet[3];
        let (_, _, gain, _) = sim::best_arbitrage(&c, 3, 1 << 32, 0).expect("the price is off after the cover");
        let _ = w;
        writeln!(out, "  The first trade after the moment (an arbitrageur selling quote back to 1.0) gains {gain}. That is the cover's slippage: alice paid it, it sits in the relay until someone trades it out, and the time is public.").unwrap();
        // The front-run: a second before, sell base (the direction that hurts her).
        let mut f = before.clone();
        let r0 = f.wallet[2];
        let stopped = match f.apply(&Action::Trade { acct: 2, sell: BASE, amount: 5_000_000, min_out: 0 }) {
            Ok(()) => f.events.iter().find_map(|e| if let Event::Trade { stopped, .. } = e { Some(*stopped) } else { None }).unwrap_or(0),
            Err(_) => 5_000_000,
        };
        let filled = 5_000_000 - stopped;
        writeln!(out, "  Front-running it the second before (mallory sells 5,000,000 base with no limit, to be bought back after the cover): the order STOPS at alice's level, {filled} of it fills. With a limit that pays the crossing mallory becomes the displacer and pays the cover's cost above spot herself.").unwrap();
        let mut f2 = before.clone();
        if f2.apply(&Action::Trade { acct: 2, sell: BASE, amount: 5_000_000, min_out: 1 }).is_ok() {
            let paid: u64 = f2.events.iter().map(|e| if let Event::Batch(b) = e { b.displacer_paid } else { 0 }).sum();
            let got = f2.wallet[2][1] - r0[1];
            // then buy the base back after the moment
            f2.apply(&Action::NewBlock { dt: 1 }).unwrap();
            let _ = f2.apply(&Action::Trade { acct: 2, sell: QUOTE, amount: got, min_out: 0 });
            let net = (f2.wallet[2][0] as i128 + f2.wallet[2][1] as i128) - (r0[0] as i128 + r0[1] as i128);
            writeln!(out, "  With the limit: she paid {paid} base for the crossing; sold back after the moment she ends {net:+}.").unwrap();
        }
        break;
    }
    out.push_str("  So: the gain at the moment is the one after any cover (trading the price back); the covered pay it. Trading ahead of the cover in the direction that hurts is stopped or paid for by the displacement rule for trades.\n");
    save("redemption-moment-covers.txt", &out);
}
