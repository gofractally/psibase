//! The property test: random action sequences from seeds, every invariant
//! after every action (src/check.rs), a failing sequence shrunk and printed
//! replayable.
//!
//! Two kinds of finding. A property that MUST hold (conservation, the
//! balance sheet, no negative balance, a refusal changes nothing, the
//! maintenance bound after every action, creation at admission, the rate's
//! bounds, the interest split, one price in a batch, a cancel paid in
//! full) fails the test. A design claim that turns out not to hold under
//! some rule is a "witness": it is shrunk, written to
//! findings/<setting>--<name>.txt and listed, and the test goes on,
//! because which rule to change is the owner's decision, not the model's.
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::{setting, SETTINGS};
use std::collections::BTreeMap;
use std::fmt::Write;

const DEEP: [&str; 4] = ["one-at-a-time", "all-at-once", "band-cancel", "S4-drain"];

fn findings_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn settings() -> Vec<(&'static str, Params, u64, usize)> {
    // "default" is rules revision 4: it has its own searches (tests/r4_*.rs).
    SETTINGS.iter().filter(|n| **n != "default").map(|n| (*n, setting(n).unwrap(), if *n == "redemption-daily-moment" || *n == "redemption-24h-notice" || *n == "r3-default" { 100 } else if *n == "note-as-written" || n.starts_with("partial") || n.starts_with("dir-fee") || n.starts_with("ref-average") { 40 } else { 8 }, if *n == "redemption-daily-moment" || *n == "redemption-24h-notice" || *n == "r3-default" || *n == "note-as-written" || n.starts_with("partial") || n.starts_with("dir-fee") || n.starts_with("ref-average") { 4000 } else { 3000 })).collect()
}

#[test]
fn random_sequences_hold_every_property() {
    let dir = findings_dir();
    let started = std::time::Instant::now();
    let mut summary = String::new();
    let mut verdict = String::new();
    let (mut steps, mut applied, mut batches) = (0u64, 0u64, 0u64);
    let only = std::env::var("ONLY").ok();
    for (name, p, seeds, len) in settings() {
        if only.as_ref().map_or(false, |o| o != name) {
            continue;
        }
        // per claim: (count, seed and index of its earliest occurrence, detail)
        let mut soft: BTreeMap<&'static str, (u64, u64, usize, String)> = BTreeMap::new();
        let mut runs: BTreeMap<u64, Vec<Action>> = BTreeMap::new();
        let (mut accruals, mut virt) = (0u64, vec![]);
        let mut partial_batches = 0u64;
        let (mut moments, mut lim_cov, mut lim_debt, mut cov_debt, mut lim_ref, mut at_lim, mut applied_here) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        for seed in 0..seeds {
            let r = random_run(p.clone(), seed, len, 37);
            steps += r.actions.len() as u64;
            applied += r.applied;
            batches += r.batches;
            accruals += r.accruals;
            virt.extend(r.virtual_liq);
            partial_batches += r.partial_batches;
            moments += r.moments;
            lim_cov += r.limit_covers;
            lim_debt += r.limit_cover_debt;
            cov_debt += r.covered_debt;
            lim_ref += r.limit_refusals;
            at_lim += r.at_limit;
            applied_here += r.applied;
            if let Some((what, i)) = r.hard {
                let prefix = what.split(':').next().unwrap().to_string();
                let small = shrink(&p, seed, &r.actions[..=i], &prefix, false);
                let w = witness(&p, seed, &what, "a property that must hold", &small);
                std::fs::write(dir.join(format!("FAILED--{name}--{prefix}.txt")), &w).unwrap();
                panic!("setting {name}, seed {seed}: {what}\nsmallest sequence found ({} actions):\n{w}", small.len());
            }
            for (n, detail, i) in r.soft {
                let e = soft.entry(n).or_insert((0, seed, i, detail.clone()));
                e.0 += 1;
                if i < e.2 {
                    *e = (e.0, seed, i, detail);
                }
            }
            runs.insert(seed, r.actions);
        }
        for (n, (count, seed, i, detail)) in &soft {
            let deep = DEEP.iter().any(|d| n.starts_with(d));
            let small = shrink(&p, *seed, &runs[seed][..=*i], n, deep);
            writeln!(summary, "{name:<30} {n:<42} {count:>6} times; smallest {:>3} actions (seed {seed})", small.len()).unwrap();
            std::fs::write(dir.join(format!("{name}--{n}.txt")), format!("# setting: {name}\n{}", witness(&p, *seed, n, detail, &small))).unwrap();
        }
        if soft.is_empty() {
            writeln!(summary, "{name:<30} nothing found").unwrap();
        }

        if name == "redemption-daily-moment" {
            let bad: Vec<&&str> = soft.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || **n == "S4-equity-not-redeemable" || n.starts_with("S4-drain")).collect();
            let refused = soft.get("cancel-refused-maker-cannot-pay-displacement").map_or(0, |e| e.0);
            verdict = format!(
                "VERDICT, redemption-daily-moment, the default switches of note section 16 (catch-up at the maintenance bound, taker fee inside both bounds, a cancel only if its maker can pay the displacement, a trade stops at a liquidation level unless its limit covers the crossing; the displaced charged the spot when the trade reaches their level; REDEMPTION RATE LIMITED: one moment a day, at most 5% of the pool's shares, pro rata, the rest carried over, paid from the reserves after the covers of its step, a deposit first nets pending requests; DEBT LIMIT: total debt of an asset at most 0.5 of the relay's reserve of it, a borrow past it refused, the rate stepping up while at it, no forced cover): {} in {} random steps over {seeds} seeds, S1 to S4 after every action; S4 in its rate-limited form (after covering everything all equity is paid out at 5% a day in a bounded number of days, S1 at every step) simulated on about one state in 15. {moments} daily moments paid shares; {lim_ref} borrows were refused at the debt limit; {at_lim} of the applied actions ended with a side at or above its limit. S3 in the owner's form: a cancel was refused {refused} times in the simulations because its maker could not pay the displacement. Exhaustive search: solvency-exhaustive.txt; stress runs: solvency-stress.txt; gaps: gaps-shortfall.txt.\n",
                if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
                seeds as usize * len
            );
            assert!(bad.is_empty(), "the default setting violated {bad:?}; see findings/");
            writeln!(summary, "{name:<30} virtual time: {accruals} interest segments, {} liquidations at a virtual time", virt.len()).unwrap();
        }
        if name.starts_with("partial") {
            let bad: Vec<&&str> = soft.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || **n == "S4-equity-not-redeemable").collect();
            let parts = partial_batches;
            verdict.push_str(&format!(
                "VERDICT, {name} (the defaults with partial liquidation by minimum cover ON{}): {} in {} random steps over {seeds} seeds, S1 to S4 after every action; {parts} partial covers were made. Not asserted: this switch is not decided.\n",
                match name { "partial" => ", the covered pay the trigger price", "partial-curve-price" => ", the covered pay the curve price", "partial-small-fills" => ", the covered pay the trigger price, and an order too small for its minimum cover is not refused: the cover is cut to the order's own volume and the order fills as far as the bound allows", _ => ", the covered pay the trigger price, a redemption paid from the OPENING reserves: the negative" },
                if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
                seeds as usize * len
            ));
        }
        // The named settings of note section 16: the older form, and every switch of the redemption rule and the debt limit.
        let what = match name {
            "redemption-24h-notice" => "the FORMER default: 24 hours' notice, each request paid whole, no debt limit",
            "no-debt-limit" => "the new default without the debt limit",
            "redeem-cutoff-1h" => "a request made less than 1 hour before the moment waits for the next",
            "redeem-cutoff-24h" => "a request made less than 24 hours before the moment waits for the next",
            "redeem-no-cancel" => "a pending request cannot be withdrawn",
            "redeem-missed-all" => "after days nobody acted, every missed moment is run",
            "deposit-does-not-net" => "a deposit does not net pending requests",
            "limit-cover" => "at the time step the weakest levels are covered down to the debt limit, at their own cost",
            "limit-cover-trade-displaces" => "cover down to the limit, and a trade that would put debt above it is the displacer",
            "limit-cuts-redemption" => "the day's redemption is cut back to what leaves debt at or under the limit",
            "limit-cover-and-cut" => "cover down to the limit and the redemption cut back",
            "limit-rate-no-ceiling" => "no rate ceiling while at the limit",
            "limit-relay-debt-only" => "only the relay's own lending counts toward the limit",
            "limit-f-1" => "the debt limit at f = 1",
            "redeem-keeps-creation" => "the day's redemption is cut back to what keeps every position at the creation bound of the smaller relay",
            "r3-default" => "rules revision 3 with redemption CONTINUOUS: 5% of the pool's shares per 24 hours, paid by the first action of every block in proportion to the time since the last payout, at most 600 s' worth, pro rata over the pending pool",
            "redeem-fifo" => "continuous redemption in strict first-come order",
            "redeem-slice-60" => "continuous redemption paid every 60 blocks",
            _ => "",
        };
        if !what.is_empty() {
            let bad: Vec<&&str> = soft.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || **n == "S4-equity-not-redeemable" || n.starts_with("S4-drain")).collect();
            verdict.push_str(&format!(
                "VERDICT, {name} ({what}): {} in {} random steps over {seeds} seeds, S1 to S4 after every action. {moments} moments paid shares; {lim_ref} borrows refused at the limit; {at_lim} of {applied_here} applied actions ended at or above a limit; covered because of the limit alone: {lim_cov} levels, {lim_debt} of debt, of {cov_debt} covered in all (their own collateral bears it).{}\n",
                if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
                seeds as usize * len,
                if name == "redemption-24h-notice" { " Asserted: this is the former default and must stay clean." } else if name == "r3-default" { " Asserted: the default of rules revision 3 must stay clean." } else { " Not asserted: a switch." }
            ));
            if name == "redemption-24h-notice" || name == "r3-default" {
                assert!(bad.is_empty(), "{name} violated {bad:?}");
            }
        }
        // The negative tests must still show their violation.
        if name.starts_with("dir-fee") {
            let bad: Vec<&&str> = soft.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || **n == "S4-equity-not-redeemable").collect();
            verdict.push_str(&format!(
                "VERDICT, {name} (the defaults with the directional fee ON, setting {}; covers at the base fee, the surcharge on the relay's part only, into its own relay-equity account): {} in {} random steps over {seeds} seeds, S1 to S4 after every action. Not asserted: this setting is not decided.\n",
                if name == "dir-fee-a" { "A: towards the slow average free, away twice the base fee plus a surcharge by distance in deviations" } else { "B: the base fee both ways, the trend's side surcharged by the gap between the fast and slow averages in deviations" },
                if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
                seeds as usize * len
            ));
        }
        if name.starts_with("ref-average") {
            let bad: Vec<&&str> = soft.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || **n == "S4-equity-not-redeemable").collect();
            verdict.push_str(&format!(
                "VERDICT, {name} (the defaults with the reference price a moving average of 600 s: {}): {} in {} random steps over {seeds} seeds, S1 to S4 after every action. Not asserted: this switch is the author's proposal.\n",
                if name == "ref-average-pays" { "the displaced are charged the average, never more than the cover cost, the taker pays the rest" } else { "a taker order stops at a liquidation level until the average is within 1% of the price there" },
                if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
                seeds as usize * len
            ));
        }
        // Redemption from opening reserves (the owner fixed "after the covers",
        // note 0a item 5): it could not always be paid, and with partial
        // liquidation on it led to S2.
        if name == "redemption-from-opening-reserves" {
            assert!(soft.contains_key("redemption-opening-reserves-unpayable"), "{name} no longer shows a redemption that the opening reserves cannot pay");
        }
        if name == "partial-redemption-opening-reserves" {
            assert!(soft.keys().any(|n| n.starts_with("S2-")), "{name} no longer shows an S2 violation");
        }
        if name == "note-as-written" || name == "band-edge-relay-cover" {
            assert!(soft.keys().any(|n| n.starts_with("S2-")), "{name} no longer shows an S2 violation");
        }
    }
    let head = format!("{steps} actions ({applied} applied, {batches} batches) in {:?}\n", started.elapsed());
    println!("{verdict}{head}{summary}");
    std::fs::write(dir.join("summary.txt"), format!("{verdict}{head}{summary}")).unwrap();
    assert!(steps >= 20_000);
}

/// Section 9: the catch-up over n periods equals n single steps. True up
/// to `max_catchup_steps`; beyond it the catch-up stops short, which is
/// what makes it constant time.
#[test]
fn rate_catch_up_equals_single_steps() {
    let m = start(Params::daily(), 1);
    let p = &m.p;
    let mut r = Rng::new(7);
    let mut longest = 0;
    for _ in 0..20_000 {
        let rate = p.rate_floor + (r.next() as u128) % (p.rate_ceiling - p.rate_floor + 1);
        let util = r.n(600_000);
        let periods = r.n(2 * p.max_catchup_steps);
        let (fast, steps) = m.catch_up(rate, util, periods);
        let mut slow = rate;
        for _ in 0..periods.min(p.max_catchup_steps) {
            slow = m.rate_step(slow, util);
        }
        assert_eq!(fast, slow, "rate {rate} util {util} periods {periods}");
        assert!(fast >= p.rate_floor && fast <= p.rate_ceiling);
        longest = longest.max(steps);
    }
    // The note: "the number of steps is bounded by how many it takes to go
    // from floor to ceiling". At the largest step, yes:
    let (_, up) = m.catch_up(p.rate_floor, 10 * p.util_target_ppm, u64::MAX);
    // Just off target the factor is nearly 1 and the count is not bounded
    // by that: without the cap it would run for as many periods as passed.
    let just_above = p.util_target_ppm + p.util_target_ppm / 100;
    let mut rate = p.rate_floor;
    let mut n = 0u64;
    while rate < p.rate_ceiling && n < 1_000_000 {
        let next = m.rate_step(rate, just_above);
        if next == rate {
            break;
        }
        rate = next;
        n += 1;
    }
    let text = format!(
        "rate catch-up: floor to ceiling takes {up} steps at the largest step; at utilisation 1% over target it takes {n} single steps, so the note's bound holds only with the cap of {} steps a catch-up (a decision the model forced)\n",
        p.max_catchup_steps
    );
    println!("{text}");
    std::fs::write(findings_dir().join("rate-catch-up.txt"), text).unwrap();
    assert!(up < p.max_catchup_steps && n > up);
}

