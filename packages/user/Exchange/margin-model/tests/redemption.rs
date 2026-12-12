//! The rate-limited redemption of note section 16 (the default), its three
//! undecided switches, the older 24-hour form, and the debt limit against
//! relay equity with the rate's second input. Each test states one rule.
use exchange_margin_model::check::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;

const LP: Acct = 0;
const ANN: Acct = 1;
const BEN: Acct = 2;
const DEP: Acct = 3;
const DAY: u64 = 86_400;

fn ok(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
/// Relay 1,000,000 / 2,000,000; ann holds 400,000 shares, ben 200,000, the lp the rest.
fn market(p: Params) -> Market {
    let mut m = Market::genesis(p, &["lp", "ann", "ben", "dep"], &[[1_000_000_000; 2]; 4], LP, 1_000_000, 2_000_000);
    ok(&mut m, Action::TransferShares { acct: LP, to: ANN, shares: 400_000 });
    ok(&mut m, Action::TransferShares { acct: LP, to: BEN, shares: 200_000 });
    m
}
fn day(m: &mut Market) {
    ok(m, Action::NewBlock { dt: DAY });
    ok(m, Action::Poke { acct: DEP });
}
fn moment(m: &Market) -> Option<(u64, u64, u64, u64, [u64; 2])> {
    m.events.iter().find_map(|e| if let Event::RedeemMoment { pending, limit, left, carried, paid, .. } = e { Some((*pending, *limit, *left, *carried, *paid)) } else { None })
}
fn lowest(m: &Market, acct: Acct, debt: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(debt).unwrap();
    while m.clone().apply(&Action::Borrow { acct, debt, amount, level }).is_err() {
        level += m.p.ratio_stride;
        assert!(level < m.p.ticks);
    }
    level
}

#[test]
fn five_percent_a_day_pro_rata_and_the_rest_carries_over() {
    let mut m = market(Params::daily());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 300_000 });
    ok(&mut m, Action::RequestRedeem { acct: BEN, shares: 100_000 });
    // Nothing leaves before the moment, whoever acts.
    ok(&mut m, Action::NewBlock { dt: DAY - 1 });
    ok(&mut m, Action::Poke { acct: DEP });
    assert!(moment(&m).is_none());
    assert_eq!((m.res, m.eq_total), ([1_000_000, 2_000_000], 1_000_000));
    // The first action at or after the moment runs it: 5% of 1,000,000 shares.
    ok(&mut m, Action::NewBlock { dt: 1 });
    ok(&mut m, Action::Poke { acct: DEP });
    assert_eq!(moment(&m), Some((400_000, 50_000, 50_000, 350_000, [50_000, 100_000])));
    assert_eq!((m.res, m.eq_total), ([950_000, 1_900_000], 950_000));
    // Pro rata: ann 3/4, ben 1/4, of the payout and of what carries over.
    assert_eq!(m.rq_view(ANN).1, [37_500, 75_000]);
    assert_eq!(m.rq_view(BEN).1, [12_500, 25_000]);
    assert_eq!((m.rq_pending_of(ANN), m.rq_pending_of(BEN)), (262_500, 87_500));
    // A second action the same day runs nothing.
    ok(&mut m, Action::Poke { acct: DEP });
    assert!(moment(&m).is_none());
    // The carry-over needs no new request: the next day pays 5% of the pool as it then stands.
    day(&mut m);
    assert_eq!(moment(&m).map(|x| (x.0, x.1, x.2)), Some((350_000, 47_500, 47_500)));
    // Proceeds wait in the contract until claimed.
    let w = m.wallet[ANN];
    ok(&mut m, Action::ClaimRedeemed { acct: ANN });
    assert_eq!([m.wallet[ANN][0] - w[0], m.wallet[ANN][1] - w[1]], [37_500 + 35_625 - 1, 75_000 + 71_250 - 1], "one atom of each stays in the pool: the index rounds down");
    assert_eq!(m.apply(&Action::ClaimRedeemed { acct: ANN }), Err(Refusal("redeem: nothing to claim")));
}

#[test]
fn a_day_nobody_acts_runs_one_moment_unless_every_missed_one_is_run() {
    for (all, left) in [(false, 50_000u64), (true, 50_000 + 47_500 + 45_125)] {
        let mut m = market(Params { redeem_missed_all: all, ..Params::daily() });
        ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 400_000 });
        ok(&mut m, Action::NewBlock { dt: 3 * DAY });
        ok(&mut m, Action::Poke { acct: DEP });
        assert_eq!(1_000_000 - m.eq_total, left, "missed moments all run: {all}");
    }
}

#[test]
fn a_deposit_first_nets_pending_requests_and_the_reserves_do_not_change() {
    let mut m = market(Params::daily());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 300_000 });
    ok(&mut m, Action::RequestRedeem { acct: BEN, shares: 100_000 });
    // A deposit of 100,000 shares takes over pending shares: paid to the redeemers at today's share value.
    let w = m.wallet[DEP];
    ok(&mut m, Action::AddEquity { acct: DEP, shares: 100_000 });
    assert_eq!((m.res, m.eq_total, m.eq[DEP]), ([1_000_000, 2_000_000], 1_000_000, 100_000));
    assert_eq!([w[0] - m.wallet[DEP][0], w[1] - m.wallet[DEP][1]], [100_000, 200_000]);
    assert_eq!((m.rq_view(ANN).1, m.rq_view(BEN).1), ([75_000, 150_000], [25_000, 50_000]));
    assert_eq!(m.rq.shares, 300_000);
    // Only net redemption counts: the day's 5% is still paid in full on top.
    day(&mut m);
    assert_eq!(moment(&m).map(|x| (x.0, x.2)), Some((300_000, 50_000)));
    // A deposit larger than the queue: the queue is paid out whole, the rest is a real deposit.
    ok(&mut m, Action::AddEquity { acct: DEP, shares: 400_000 });
    assert_eq!((m.rq.shares, m.rq.units, m.eq_total), (0, 0, 950_000 + 150_000));
    assert_eq!(m.res, [950_000 + 150_000, 1_900_000 + 300_000]);
    day(&mut m);
    assert!(moment(&m).is_none());
    // The switch "the depositor chose not to net".
    let mut m = market(Params { deposit_nets: false, ..Params::daily() });
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 300_000 });
    ok(&mut m, Action::AddEquity { acct: DEP, shares: 100_000 });
    assert_eq!((m.rq.shares, m.eq_total), (300_000, 1_100_000));
}

#[test]
fn the_cutoff_makes_a_late_request_wait_for_the_next_moment() {
    for (name, late_takes_part) in [("redemption-daily-moment", true), ("redeem-cutoff-1h", false), ("redeem-cutoff-24h", false)] {
        let mut m = market(setting(name).unwrap());
        ok(&mut m, Action::NewBlock { dt: DAY - 1800 });
        // Half an hour before the moment.
        ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 10_000 });
        ok(&mut m, Action::NewBlock { dt: 1800 });
        ok(&mut m, Action::Poke { acct: DEP });
        assert_eq!(moment(&m).is_some(), late_takes_part, "{name}");
        day(&mut m);
        assert_eq!(m.rq_pending_of(ANN), 0, "{name}: paid a day later at the latest");
        assert_eq!(m.rq_view(ANN).1[0], 10_000);
    }
    // With a 24-hour cutoff a request made exactly at a moment is in time for the next.
    let mut m = market(setting("redeem-cutoff-24h").unwrap());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 10_000 });
    day(&mut m);
    assert!(moment(&m).is_some());
}

#[test]
fn a_request_can_be_withdrawn_unless_the_switch_says_not() {
    let mut m = market(Params::daily());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 300_000 });
    ok(&mut m, Action::RequestRedeem { acct: BEN, shares: 100_000 });
    day(&mut m);
    // What is left of the request comes back as shares; what was paid stays paid.
    ok(&mut m, Action::CancelRedeem { acct: ANN });
    assert_eq!((m.eq[ANN], m.rq_pending_of(ANN), m.rq.shares), (100_000 + 262_500, 0, 87_500));
    assert_eq!(m.wallet[ANN][0], 1_000_000_000 + 37_500);
    let mut m = market(setting("redeem-no-cancel").unwrap());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 300_000 });
    assert_eq!(m.apply(&Action::CancelRedeem { acct: ANN }), Err(Refusal("redeem: a request cannot be withdrawn")));
}

#[test]
fn the_older_24_hour_form_still_pays_a_request_whole() {
    let mut m = market(setting("redemption-24h-notice").unwrap());
    ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 400_000 });
    ok(&mut m, Action::NewBlock { dt: DAY });
    ok(&mut m, Action::Poke { acct: DEP });
    assert_eq!((m.res, m.eq_total), ([600_000, 1_200_000], 600_000));
    assert_eq!(m.wallet[ANN][0], 1_000_000_000 + 400_000);
}

/// The pool's index over a long life: requests, moments, partial netting
/// (which makes units per share grow fast and forces generations to end),
/// withdrawals and claims; S1 and the pool's own sums hold throughout and
/// nothing is paid twice.
#[test]
fn the_pending_pool_keeps_its_sums_over_many_generations() {
    let mut m = market(Params::daily());
    let mut r = exchange_margin_model::gen::Rng::new(4);
    let (mut gens, mut rescaled) = (0, 0);
    for i in 0..6000u64 {
        let a = 1 + r.n(3) as Acct;
        let act = match r.n(10) {
            0..=2 => Action::RequestRedeem { acct: a, shares: 1 + m.eq[a] * r.n(100) / 100 },
            // Netting all but a sliver of the queue: units per share jumps.
            3..=5 => Action::AddEquity { acct: a, shares: (m.rq.shares.saturating_sub(1 + r.n(3))).max(1) },
            6 => Action::CancelRedeem { acct: a },
            7 => Action::ClaimRedeemed { acct: a },
            8 => Action::AddEquity { acct: a, shares: 1 + r.n(50_000) },
            _ => Action::NewBlock { dt: DAY },
        };
        let before = m.clone();
        if m.apply(&act).is_ok() {
            invariants(&m).unwrap_or_else(|e| panic!("step {i}, {act}: {e}"));
        } else {
            m.events.clear();
            assert!(m == Market { events: vec![], ..before }, "a refusal changed the state");
        }
        gens = m.rq.gen;
        rescaled = m.rq.closed.iter().filter(|c| c.1).count();
    }
    assert!(gens > 50 && rescaled > 5, "generations {gens}, of which ended by fineness {rescaled}");
    // Everything out: what is held for the pool and cannot be claimed is the remainder.
    for a in 1..4 {
        let _ = m.apply(&Action::CancelRedeem { acct: a });
        let _ = m.apply(&Action::ClaimRedeemed { acct: a });
    }
    invariants(&m).unwrap();
    let text = format!("pending pool over 6000 random steps: {gens} generations, {rescaled} ended because units per share passed 2^48; unclaimable remainder held at the end: {:?} atoms; shares added to the permanent lock: {}\n", m.rq.held, m.eq_locked - 1000);
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings/redemption-pool-index.txt"), text).unwrap();
    assert!(m.rq.held[0] < 20_000 && m.rq.held[1] < 20_000);
}

#[test]
fn all_equity_is_redeemable_eventually() {
    let mut m = market(Params::daily());
    let l = lowest(&m, DEP, QUOTE, 200_000);
    ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 200_000, level: l });
    let (covered, bad) = s2_liquidate_all(&m);
    assert!(bad.is_none());
    // ln(1,000,000 / 1,000) / -ln(0.95) = 135 days, and the tail of single shares.
    let days = s4_drain(&covered).unwrap();
    assert!((130..=200).contains(&days), "{days}");
}

// ---------------------------------------------------------------- the debt limit

#[test]
fn a_borrow_that_would_pass_the_debt_limit_is_refused() {
    // f = 0.25: at most 500,000 of quote debt on a quote reserve of 2,000,000.
    let mut m = market(Params { debt_limit_ppm: 250_000, ..Params::daily() });
    let l = lowest(&m, DEP, QUOTE, 500_000);
    assert_eq!(m.clone().apply(&Action::Borrow { acct: DEP, debt: QUOTE, amount: 500_001, level: l + 40 }), Err(Refusal("borrow: above the debt limit")));
    ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 500_000, level: l });
    assert!(m.at_limit(QUOTE));
    // Without the limit the creation bound alone admits it.
    let mut m = market(setting("no-debt-limit").unwrap());
    ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 500_001, level: l + 40 });
}

#[test]
fn at_the_limit_the_rate_steps_up_every_period_whatever_utilisation_says() {
    // f = 0.05 is below the rate's target utilisation (10.6%): alone, utilisation would lower the rate.
    let p = Params { debt_limit_ppm: 50_000, ..Params::daily() };
    let mut m = market(p.clone());
    let l = lowest(&m, DEP, QUOTE, 100_000);
    ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 100_000, level: l + 20 });
    let r0 = m.debt[QUOTE].rate;
    for _ in 0..3 {
        ok(&mut m, Action::NewBlock { dt: 3600 });
        ok(&mut m, Action::Poke { acct: LP });
    }
    assert_eq!(m.debt[QUOTE].rate, r0 * 105 / 100 * 105 / 100 * 105 / 100);
    // Under the limit the ordinary adjustment takes over from where the rate stands: down.
    ok(&mut m, Action::Repay { acct: DEP, debt: QUOTE, ppm: 100_000 });
    let r1 = m.debt[QUOTE].rate;
    ok(&mut m, Action::NewBlock { dt: 3600 });
    ok(&mut m, Action::Poke { acct: LP });
    assert!(m.debt[QUOTE].rate < r1);
    // The ceiling holds at the limit by default; the variant lifts it.
    for (no_ceiling, above) in [(false, false), (true, true)] {
        let mut m = market(Params { limit_rate_no_ceiling: no_ceiling, rate_initial: p.rate_ceiling, ..p.clone() });
        ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 100_000, level: l + 60 });
        ok(&mut m, Action::NewBlock { dt: 7200 });
        ok(&mut m, Action::Poke { acct: LP });
        assert_eq!(m.debt[QUOTE].rate > p.rate_ceiling, above);
    }
}

#[test]
fn the_limit_variants_at_a_redemption_cover_down_or_cut_back() {
    let run = |name: &str| -> (Market, u64, u64) {
        let mut m = market(Params { debt_limit_ppm: 250_000, ..setting(name).unwrap() });
        let l = lowest(&m, DEP, QUOTE, 490_000);
        ok(&mut m, Action::Borrow { acct: DEP, debt: QUOTE, amount: 245_000, level: l + 30 });
        ok(&mut m, Action::Borrow { acct: LP, debt: QUOTE, amount: 245_000, level: l + 60 });
        ok(&mut m, Action::RequestRedeem { acct: ANN, shares: 400_000 });
        day(&mut m);
        let covered = m.events.iter().map(|e| if let Event::LimitCover { debt, .. } = e { *debt } else { 0 }).sum();
        let left = moment(&m).unwrap().2;
        (m, covered, left)
    };
    // Default (the rate only): the redemption leaves in full and debt stands above the limit.
    let (m, covered, left) = run("redemption-daily-moment");
    assert_eq!((covered, left), (0, 50_000));
    assert!(m.limit_debt(QUOTE) > m.debt_limit(QUOTE).unwrap());
    // Cover down: the weakest level is covered at the step, before the shares are paid.
    let (m, covered, left) = run("limit-cover");
    assert!(covered > 245_000 && left == 50_000 && m.debt[QUOTE].pos[DEP].is_none() && m.debt[QUOTE].pos[LP].is_some());
    assert!(m.limit_debt(QUOTE) <= m.debt_limit(QUOTE).unwrap());
    // Cut back: less than 5% leaves, nothing is covered, debt ends at the limit.
    let (m, covered, left) = run("limit-cuts-redemption");
    assert!(covered == 0 && left > 0 && left < 50_000, "{left}");
    assert!(m.limit_debt(QUOTE) <= m.debt_limit(QUOTE).unwrap());
    assert!(m.limit_debt(QUOTE) as u128 * 1_000_000 > (m.debt_limit(QUOTE).unwrap() as u128 - 1) * 1_000_000 - 2_000_000);
}
