//! The adversaries. Each is a seeded program that sees all state and plays
//! one or two attacker accounts among honest scripted users, in episodes
//! (a fresh small world each), until its step budget is spent or its bound
//! is broken. Each states the claim it tries to break and the bound.
//!
//! The bounds were written before the strategies were run against the
//! correct model; what they then showed is in FINDINGS.md.

use crate::*;
use ex_model::fault::{Fault, Faults};
use ex_model::math::BID;
use ex_model::math::{
    all_base, back, max_base, min_base, quote_ceil, quote_floor, sell_room, too_small, Price, Px,
    ASK, MIN_RESERVE, M_MAX, PRICES, X_MAX,
};
use ex_model::model::{Action, Answer, Event, Model};
use ex_model::Address;
use std::collections::BTreeMap;

pub struct Strategy {
    pub name: &'static str,
    /// What the attacker tries to break.
    pub claim: &'static str,
    /// What must hold whatever the attacker does.
    pub bound: &'static str,
    pub run: fn(&mut Run),
}

pub struct Run {
    pub name: &'static str,
    pub seed: u64,
    pub rng: Rng,
    pub budget: u64,
    pub faults: Faults,
    pub check: bool,
    pub steps: u64,
    pub episodes: u64,
    /// Named figures: `max ...`, `min ...`, `sum ...` by the key's first word.
    pub measures: BTreeMap<String, f64>,
    pub finding: Option<Finding>,
    pub stats: Stats,
    /// Every world of the run, when asked for (the export).
    pub keep: Option<Vec<World>>,
    /// Play the whole budget after a finding (the first is kept), so that a
    /// known finding does not hide what lies behind it.
    pub go_on: bool,
    /// How often the bound was broken.
    pub breaks: u64,
    /// Only a finding whose text has this counts (a hunt for one fault,
    /// past what the strategy finds on the correct model).
    pub want: Option<&'static str>,
}

impl Run {
    pub fn done(&self) -> bool {
        (self.finding.is_some() && !self.go_on) || self.steps >= self.budget
    }
    fn world(&self, tokens: &[(u32, u8)], funds: &[(&str, u32, u64)], max_levels: u32) -> World {
        World::new(tokens, funds, max_levels, self.faults, self.check)
    }
    /// Notes a figure; the key's first word says how it is kept.
    pub fn note(&mut self, key: &str, v: f64) {
        let e = self.measures.entry(key.to_string());
        match key.split(' ').next() {
            Some("max") => {
                let x = e.or_insert(f64::MIN);
                *x = x.max(v);
            }
            Some("min") => {
                let x = e.or_insert(f64::MAX);
                *x = x.min(v);
            }
            _ => *e.or_insert(0.0) += v,
        }
    }
    /// The bound of the strategy is broken in this world.
    fn fail(&mut self, w: &World, text: String, predicate: Predicate) {
        if self.want.is_some_and(|t| !text.contains(t)) {
            return;
        }
        self.breaks += 1;
        if self.finding.is_none() {
            self.finding = Some(Finding {
                strategy: self.name,
                seed: self.seed,
                text,
                predicate,
                world: w.clone(),
            });
        }
    }
    /// The episode is over: counts it; an invariant or alarm is a finding.
    fn end(&mut self, w: World) {
        self.steps += w.steps.len() as u64;
        self.episodes += 1;
        let s = &mut self.stats;
        s.accepted += w.stats.accepted;
        s.refused += w.stats.refused;
        s.max_transfers = s.max_transfers.max(w.stats.max_transfers);
        s.max_events = s.max_events.max(w.stats.max_events);
        s.max_rows = s.max_rows.max(w.stats.max_rows);
        s.max_growth = s.max_growth.max(w.stats.max_growth);
        if let Some((i, text)) = w.violation.clone() {
            let prefix = text.split(':').next().unwrap_or("").to_string();
            self.fail(
                &w,
                format!("step {i}: {text}"),
                Predicate::Violation(prefix),
            );
        }
        if let Some(kept) = &mut self.keep {
            kept.push(w);
        }
    }
}

pub fn run(s: &Strategy, seed: u64, budget: u64, faults: Faults, check: bool) -> Run {
    let mut r = Run {
        name: s.name,
        seed,
        rng: Rng::new(seed),
        budget,
        faults,
        check,
        steps: 0,
        episodes: 0,
        measures: BTreeMap::new(),
        finding: None,
        stats: Stats::default(),
        keep: None,
        go_on: false,
        breaks: 0,
        want: None,
    };
    (s.run)(&mut r);
    r
}

/// As `run` on the correct model, playing the whole budget whatever is found.
pub fn run_on(s: &Strategy, seed: u64, budget: u64) -> Run {
    let mut r = Run {
        name: s.name,
        seed,
        rng: Rng::new(seed),
        budget,
        faults: Faults::NONE,
        check: true,
        steps: 0,
        episodes: 0,
        measures: BTreeMap::new(),
        finding: None,
        stats: Stats::default(),
        keep: None,
        go_on: true,
        breaks: 0,
        want: None,
    };
    (s.run)(&mut r);
    r
}

/// The worlds of one run, as played: each is a trace any engine can replay.
pub fn traces(s: &Strategy, seed: u64, budget: u64) -> Vec<World> {
    let mut r = Run {
        name: s.name,
        seed,
        rng: Rng::new(seed),
        budget,
        faults: Faults::NONE,
        check: true,
        steps: 0,
        episodes: 0,
        measures: BTreeMap::new(),
        finding: None,
        stats: Stats::default(),
        keep: Some(vec![]),
        go_on: true,
        breaks: 0,
        want: None,
    };
    (s.run)(&mut r);
    r.keep.unwrap()
}

/// A planted fault and the strategy meant to find it. `want`: the words
/// the finding must have, where the strategy also finds something on the
/// correct model. Listed by `ex-stress faults`, asserted by the tests.
pub struct Planted {
    pub fault: Fault,
    pub strategy: &'static str,
    pub want: Option<&'static str>,
}

const fn planted(fault: Fault, strategy: &'static str) -> Planted {
    Planted {
        fault,
        strategy,
        want: None,
    }
}

pub const PLANTED: &[Planted] = &[
    planted(Fault::MintBeforeFee, "first-entrant"),
    planted(Fault::EnterRoundsDown, "first-entrant"),
    planted(Fault::PoolSellRoundsUp, "rounding"),
    planted(Fault::PoolBuyRoundsDown, "rounding"),
    planted(Fault::TakeSellRoundsUp, "rounding"),
    planted(Fault::TakeBuyRoundsDown, "rounding"),
    planted(Fault::ExitRoundsUp, "rounding"),
    planted(Fault::EnterAtLeastIgnored, "sandwich"),
    planted(Fault::BoundByDivision, "sandwich"),
    planted(Fault::LevelLimitOffByOne, "capping"),
    planted(Fault::JoinRoundsUp, "queue-jump"),
    planted(Fault::CancelPaysTwice, "claim-race"),
    planted(Fault::DueNotReduced, "claim-race"),
    planted(Fault::ClaimFromOtherDue, "claim-race"),
    planted(Fault::CancelAllBoundOff, "cancel-all"),
    planted(Fault::CancelKeepsR, "cancel-all"),
    planted(Fault::MintBeforeFee, "fee-evasion"),
    planted(Fault::PotLeftOut, "first-entrant"),
    Planted {
        fault: Fault::TakeFeeNotTaken,
        strategy: "tape",
        want: Some("walking the pool to print"),
    },
    Planted {
        fault: Fault::TradedQuoteWithFee,
        strategy: "tape",
        want: Some("the tape says"),
    },
    planted(Fault::LevelLimitOffByOne, "exhaustion"),
    Planted {
        fault: Fault::DustKept,
        strategy: "dust",
        want: Some("LEVEL rows"),
    },
    // (Since point 6, 3 nothing of `due` is left behind by the last order,
    // so what the unswept open generation leaves is its row.)
    Planted {
        fault: Fault::OpenDustKept,
        strategy: "dust",
        want: Some("generations are still stored"),
    },
    Planted {
        fault: Fault::LastFromAmounts,
        strategy: "tape",
        want: Some("set the last price"),
    },
    planted(Fault::SweepToFirstMarket, "two-markets"),
    planted(Fault::Product128, "precision"),
    planted(Fault::MinPoolIgnored, "precision"),
    planted(Fault::ShareTokenSpecial, "stacked"),
    planted(Fault::DueNotGrown, "omniscient"),
    planted(Fault::BurnSkipped, "omniscient"),
    // Point 6: the pool's kept product.
    planted(Fault::ProductNotSetAtEntry, "first-entrant"),
    planted(Fault::ProductNotSetAtExit, "rounding"),
    // (`stacked` plays its twin on the correct model, so it sees any figure
    // that differs: a leg that costs nothing breaks no bound of its own.)
    planted(Fault::FreeLeg, "stacked"),
    // Point 6, 3: the order alone in its generation is paid all of its `due`.
    planted(Fault::LastClaimLeavesDue, "dust"),
    // Point 6, (a): a bid taken whole is paid the base its whole quote buys
    // (the rule before breaks no bound either: the twin sees the figures).
    planted(Fault::BidWholeByFloor, "stacked"),
    planted(Fault::BidWholeOneMore, "capping"),
];

/// How a planted fault was found.
pub struct Hunt {
    pub steps: u64,
    pub seed: u64,
    /// By the strategy's own bound with the invariants off, or only with them on.
    pub by_bound: bool,
    pub finding: Finding,
}

/// Plays `strategy` on a model with `faults`, seed after seed from 1, until
/// it finds something or `budget` steps are spent. First with the model's
/// invariants off, so that the strategy's own bound has to catch it; then,
/// if that found nothing, with them on.
pub fn hunt(p: &Planted, budget: u64) -> Option<Hunt> {
    let s = by_name(p.strategy).expect("a strategy");
    for by_bound in [true, false] {
        let mut steps = 0;
        let mut seed = 1;
        while steps < budget {
            let mut r = Run {
                name: s.name,
                seed,
                rng: Rng::new(seed),
                budget: (budget - steps).min(5_000),
                faults: Faults::one(p.fault),
                check: !by_bound,
                steps: 0,
                episodes: 0,
                measures: BTreeMap::new(),
                finding: None,
                stats: Stats::default(),
                keep: None,
                go_on: false,
                breaks: 0,
                want: p.want,
            };
            (s.run)(&mut r);
            steps += r.steps.max(1);
            if let Some(finding) = r.finding {
                return Some(Hunt {
                    steps,
                    seed,
                    by_bound,
                    finding,
                });
            }
            seed += 1;
        }
    }
    None
}

pub const ALL: &[Strategy] = &[
    Strategy { name: "first-entrant", claim: "the first entrant of a pool (also of a pool on share tokens) swells the share price and takes from the second", bound: "a second entrant who leaves at once gets back what was paid in for him, less at most 4 atoms a token, and never more; a gift to the pool's row is refused", run: first_entrant },
    Strategy { name: "rounding", claim: "many minimum-size takes, places, cancels, entries and exits in every direction add up to a gain", bound: "among passive honest users, an attacker who ends with the base he began with never ends with more quote; a level alone pays a taker base times price rounded against the taker", run: rounding },
    Strategy { name: "sandwich", claim: "trading just before and after a victim's single-token entry or large take takes more than the victim allowed", bound: "the victim never gets fewer shares or base than `atLeast` nor pays past `worstPrice`; around a take the attacker's gain is at most what the same base costs alone against `worstPrice`; around an entry it is at most what the victim and the other pool holders lost, at the price before, against the entry alone, and the other holders are no worse off at the pool's own price", run: sandwich },
    Strategy { name: "capping", claim: "minimum orders on the next `max_levels` grid positions make a victim's market order fail, cost it funds, or fill it past a price", bound: "the take is accepted, crosses at most `max_levels` levels, moves exactly its result out of and into the victim's spot rows, and costs no more than the same base would from the pool alone", run: capping },
    Strategy { name: "queue-jump", claim: "an order placed later takes the fills of one placed earlier", bound: "at the same price a later order is filled pro rata and joining never lowers what an earlier order can take back or claim; ahead of it costs one grid step of price", run: queue_jump },
    Strategy { name: "claim-race", claim: "claims and cancels interleaved with fills, repeated claims, and claims after the close pay an order twice or more than its share", bound: "a claim repeated at once pays nothing; an order is paid at most its base sold at the level's price plus one atom a take; every atom the takers paid is claimed, swept to the pool, or still in PAID", run: claim_race },
    Strategy { name: "cancel-all", claim: "`cancelAll` removes more than its bound, or returns other than what the orders hold", bound: "`cancelAll` removes min(32, open orders), within its transfer and event bounds; with no fills every atom comes back", run: cancel_all },
    Strategy { name: "fee-evasion", claim: "entering and leaving the pool, around one's own trade or instead of it, trades without the fee", bound: "a single-token entry and exit gives up at least what a take of the base it sold gives up; with a share f of the pool during his own take the trader still loses at least (1 - f) of that take's fee", run: fee_evasion },
    Strategy { name: "tape", claim: "the last price and the tape can be moved cheaply by trading with oneself, by dust, or by one's own far level", bound: "the tape says what was traded (base, quote without the fee); moving `last` by d costs at least what moving the pool / filling the levels to d costs: a print is never far (1%) from where it leaves the pool, never cheaper than the walk there, and the walk costs at least the fee on its volume", run: tape },
    Strategy { name: "exhaustion", claim: "an attacker makes others' actions write unbounded rows, transfers or events", bound: "a take makes at most max_levels + 3 transfers, an entry or a placing max_levels + 4, cancelAll 96; events within live.md R-D; an action stores at most 6 new rows", run: exhaustion },
    Strategy { name: "dust", claim: "dust stays in level and PAID rows after everything is cancelled and claimed", bound: "when no order is left, every LEVEL row and every PAID row is zero and no generation is stored", run: dust },
    Strategy { name: "precision", claim: "tokens of precision 0 and 8 and a supply near the u64 maximum break arithmetic or lock others out", bound: "no invariant breaks, no state makes a small honest take answer `overflow`, and an order that only rests can take back what it rested, less at most 2 atoms, which is all another order's take-back may rise by; none falls", run: precision },
    Strategy { name: "stacked", claim: "markets on share tokens, two deep, behave differently from markets on plain tokens", bound: "the same actions on a market of share tokens and on its twin of plain tokens give the same results, refusals and amounts; no invariant breaks", run: stacked },
    Strategy { name: "two-markets", claim: "two unrelated markets that share a token (as quote of both, as base of both, or as quote of one and base of the other) can be played against each other", bound: "an action on one market changes no figure, level, order or row of the other; among passive users an attacker who plays both never ends with more of one token and no less of the others; no invariant breaks", run: two_markets },
    Strategy { name: "omniscient", claim: "a greedy attacker who tries every candidate action on a copy of the state and plays the best finds a state that breaks a rule", bound: "no invariant breaks and no alarm fires", run: omniscient },
];

pub fn by_name(name: &str) -> Option<&'static Strategy> {
    ALL.iter().find(|s| s.name == name)
}

const RICH: u64 = 1_000_000_000_000_000;
const PEOPLE: [&str; 6] = ["alice", "bob", "carol", "victor", "mallory", "mallet"];

/// The usual world: tokens 1 (base) and 2 (quote), market 1 by alice.
fn usual(run: &mut Run, fees: &[u32], max_levels: u32) -> (World, u32) {
    let bp = run.rng.pick(&[0u8, 4, 4, 8]);
    let qp = run.rng.pick(&[0u8, 4, 8]);
    let mut funds = vec![];
    for who in PEOPLE {
        funds.push((who, 1, RICH));
        funds.push((who, 2, RICH));
    }
    let mut w = run.world(&[(1, bp), (2, qp)], &funds, max_levels);
    let x = unit(bp).max(1_000_000) * run.rng.range(1, 1000);
    let (num, den) = run
        .rng
        .pick(&[(1u64, 100u64), (37, 100), (1, 1), (100, 1), (2500, 1)]);
    let y = ((x as u128 * num as u128 / den as u128) as u64).max(4096);
    let fee = run.rng.pick(fees);
    w.act("alice", create(1, 2, x, y, fee))
        .expect("the usual market");
    (w, fee)
}

/// The index of the grid price at or under the pool's price; 0 where the
/// pool's price is under every price of the grid (N6: a pool of under 512
/// quote atoms and over 2^55 times as many of the base).
fn touch(w: &World, market: u32) -> u32 {
    let m = &w.m.markets[&market];
    back(
        BUY,
        Ratio {
            quote: m.y,
            base: m.x,
        },
        Faults::NONE,
    )
    .map_or(0, |p| p.index())
}

/// The least order that may rest at `p`.
fn least(p: Price, bp: u8) -> u64 {
    let mut b = min_base(p, bp) as u64;
    while too_small(b, p, bp, Faults::NONE) {
        b *= 2;
    }
    b
}

fn px(base_price: f64) -> BTreeMap<u32, f64> {
    BTreeMap::from([(1, base_price), (2, 1.0)])
}

// ---------------------------------------------------------------------------

fn first_entrant(run: &mut Run) {
    while !run.done() {
        let on_shares = run.rng.chance(2);
        let bp = run.rng.pick(&[0u8, 4, 8]);
        let mut funds = vec![];
        for who in ["alice", "mallory", "victor"] {
            funds.push((who, 1, RICH));
            funds.push((who, 2, RICH));
        }
        let mut w = run.world(&[(1, bp), (2, 4)], &funds, 32);
        w.wallet("mallory", 1, 1_000_000);
        w.wallet("mallory", 2, 1_000_000);
        // The market under attack: `mk`, of tokens (base, 2).
        let (mk, base) = if on_shares {
            let x = unit(bp) * 1000;
            w.act("alice", create(1, 2, x, x.max(4096), 1000))
                .expect("market 1");
            for who in ["mallory", "victor"] {
                w.act(who, enter(1, x * 10, x.max(4096) * 10, 0))
                    .expect("shares of market 1");
            }
            (2, 3)
        } else {
            (1, 1)
        };
        // Her market is as small as she likes (N6: one atom of each is a
        // pool): one share that is the whole pool, a few, or whole units.
        let k = run.rng.range(1, 3);
        let x = k * run.rng.pick(&[1, 1, unit(bp)]);
        let y = match run.rng.below(3) {
            0 => 1,
            1 => run.rng.range(2, 2047),
            _ => run.rng.range(2048, 1_000_000),
        };
        let fee = run.rng.pick(&[0u32, 1000, 100_000]);
        w.act("mallory", create(base, 2, x, y, fee))
            .expect("the attacker's market");
        // A gift to the pool's row, to swell a share: Tokens refuses it.
        for token in [1, 2] {
            let gift = Action::TokensTransfer {
                token,
                from: Address::wallet("mallory"),
                to: Address::pool(mk),
                amount: 1_000_000,
            };
            if w.act("mallory", gift).is_ok() {
                run.fail(
                    &w,
                    format!("a gift of token {token} to the pool's row was accepted"),
                    Predicate::Whole,
                );
            }
        }
        // Trades with herself, to fill the pot and move the price.
        for _ in 0..run.rng.below(60) {
            let m = w.m.markets[&mk].clone();
            let a = match run.rng.below(4) {
                0 => take(mk, SELL, run.rng.range(1, m.x.max(2) * 2), ANY_SELL, 0),
                1 => take(mk, BUY, run.rng.range(1, m.x.max(2)), ANY_BUY, 0),
                2 => {
                    let p = Price::at(touch(&w, mk) + 1 + run.rng.below(3) as u32);
                    post(mk, SELL, least(p, m.bp) * run.rng.range(1, 5), ratio_of(p))
                }
                _ => enter(mk, run.rng.below(m.x), run.rng.below(m.y), 0),
            };
            let _ = w.act("mallory", a);
        }
        // The victim enters with what he has, and leaves at once.
        let m = w.m.markets[&mk].clone();
        let (a, b) = match run.rng.below(3) {
            0 => (run.rng.range(1, m.x * 50), 0),
            1 => (0, run.rng.range(1, m.y * 50)),
            _ => (run.rng.range(1, m.x * 50), run.rng.range(1, m.y * 50)),
        };
        let before = [w.spot("victor", base), w.spot("victor", 2)];
        if let Ok(out) = w.act("victor", enter(mk, a, b, 0)) {
            let Answer::Enter(r) = out.result else {
                unreachable!()
            };
            let paid = [r.paid_in.base, r.paid_in.quote];
            let mid = [w.spot("victor", base), w.spot("victor", 2)];
            let left = w.act("victor", exit(mk, r.shares)).is_ok();
            let after = [w.spot("victor", base), w.spot("victor", 2)];
            if left {
                for i in 0..2 {
                    let out = after[i] - mid[i];
                    if out > paid[i] {
                        run.fail(
                            &w,
                            format!(
                                "the second entrant paid in {} and took out {out} of token {}",
                                paid[i],
                                [base, 2][i]
                            ),
                            Predicate::Whole,
                        );
                    }
                    if out + 4 < paid[i] {
                        run.fail(&w, format!("the second entrant paid in {} and got back {out} of token {}: {} atoms lost", paid[i], [base, 2][i], paid[i] - out), Predicate::Whole);
                    }
                    run.note(
                        "max atoms of a token the second entrant lost on what was paid in",
                        (paid[i] - out.min(paid[i])) as f64,
                    );
                }
                // All he is out of pocket is the conversion he asked for.
                let p = w.price(mk);
                let lost =
                    (before[0] as f64 - after[0] as f64) * p + (before[1] as f64 - after[1] as f64);
                let fee = r.fee as f64 * if r.sold.base > 0 { p } else { 1.0 };
                run.note("max second entrant's whole loss with the price impact of his own conversion, as multiples of its fee (pool price after)", if fee > 0.0 { lost / fee } else { 0.0 });
                run.note("sum entries followed", 1.0);
            } else {
                run.note("sum exits refused (they would empty the pool)", 1.0);
            }
        } else {
            run.note("sum entries refused", 1.0);
        }
        run.end(w);
    }
}

fn rounding(run: &mut Run) {
    while !run.done() {
        let (mut w, _fee) = usual(run, &[0, 300, 1000, 3000, 100_000], 32);
        let bp = w.m.markets[&1].bp;
        // Passive honest orders around the price.
        let at = touch(&w, 1);
        for k in 0..3 {
            let (pa, pb) = (Price::at(at + 1 + k), Price::at(at - 1 - k));
            let _ = w.act(
                "bob",
                post(1, SELL, least(pa, bp) * run.rng.range(1, 50), ratio_of(pa)),
            );
            let _ = w.act(
                "carol",
                post(1, BUY, least(pb, bp) * run.rng.range(1, 50), ratio_of(pb)),
            );
        }
        let start = [w.spot("mallory", 1), w.spot("mallory", 2)];
        let n = run.rng.range(20, 400);
        let mut actions = 0u64;
        for _ in 0..n {
            let at = touch(&w, 1);
            let m = w.m.markets[&1].clone();
            let tiny = run.rng.range(1, 3) * run.rng.pick(&[1u64, 1, 1, least(Price::at(at), bp)]);
            let a = match run.rng.below(15) {
                0 | 1 => take(1, BUY, tiny, ANY_BUY, 0),
                2 | 3 => take(1, SELL, tiny, ANY_SELL, 0),
                12..=14 => {
                    // A few atoms out of the nearest level: what walks the
                    // pool to its price, and a little more.
                    let sell = run.rng.chance(2);
                    let (side, book) = if sell { (SELL, BID) } else { (BUY, ASK) };
                    match w.m.best(1, book) {
                        Some((key, g)) => {
                            let p = Price::from_rank(key.2);
                            let r = w.m.levels[&key].gens[&g].r;
                            let holds = if sell { max_base(r, p) } else { r };
                            let whole = w
                                .peek("mallory", &take(1, side, u64::MAX / 4, ratio_of(p), 0))
                                .ok()
                                .and_then(|(_, o)| answer_take(&o).map(|t| t.base))
                                .unwrap_or(0);
                            let a = take(
                                1,
                                side,
                                whole.saturating_sub(holds) + run.rng.range(1, 5),
                                ratio_of(p),
                                0,
                            );
                            if whole == holds && whole > 0 {
                                // The pool is at the level's price: the level alone answers,
                                // and rounds against the taker.
                                if let Ok((_, o)) = w.peek("mallory", &a) {
                                    let t = answer_take(&o).unwrap();
                                    let (floor, ceil) = (
                                        quote_floor(t.base, p).unwrap_or(0),
                                        quote_ceil(t.base, p).unwrap_or(u64::MAX),
                                    );
                                    if (sell && t.quote > floor) || (!sell && t.quote < ceil) {
                                        let mut shown = w.clone();
                                        let _ = shown.act("mallory", a.clone());
                                        run.fail(&shown, format!("a level at {p:?} traded {} base for {} quote: rounded for the taker ({floor} down, {ceil} up)", t.base, t.quote), Predicate::Whole);
                                    }
                                    run.note("sum takes answered by a level alone", 1.0);
                                }
                            }
                            a
                        }
                        None => take(1, side, tiny, if sell { ANY_SELL } else { ANY_BUY }, 0),
                    }
                }
                4 => {
                    let p = Price::at(at + 1 + run.rng.below(4) as u32);
                    place(
                        1,
                        SELL,
                        least(p, bp) + run.rng.below(3),
                        ratio_of(p),
                        run.rng.below(2) as u8,
                    )
                }
                5 => {
                    let p = Price::at(at - 1 - run.rng.below(4) as u32);
                    place(
                        1,
                        BUY,
                        least(p, bp) + run.rng.below(3),
                        ratio_of(p),
                        run.rng.below(2) as u8,
                    )
                }
                6 | 7 => match w.orders_of("mallory").first() {
                    Some(id) if run.rng.chance(2) => Action::Cancel { order: *id },
                    Some(id) => Action::Claim { order: *id },
                    None => take(1, BUY, 1, ANY_BUY, 0),
                },
                8 => enter(1, run.rng.below(50), 0, 0),
                9 => enter(1, 0, run.rng.below(50 + (m.y / m.x.max(1)) * 50), 0),
                10 => enter(
                    1,
                    run.rng.range(1, 50),
                    run.rng.range(1, 50) * (m.y / m.x.max(1)).max(1),
                    0,
                ),
                _ => exit(1, run.rng.range(1, w.spot("mallory", 3).max(1))),
            };
            actions += w.act("mallory", a).is_ok() as u64;
        }
        // Everything back, then exactly the base she began with.
        let mut flat = w.liquidate("mallory");
        for _ in 0..4 {
            let base = w.spot("mallory", 1);
            if base > start[0] {
                flat &= w
                    .act("mallory", take(1, SELL, base - start[0], ANY_SELL, 0))
                    .is_ok();
            } else if base < start[0] {
                flat &= w
                    .act(
                        "mallory",
                        take(1, BUY, start[0] - base, ANY_BUY, start[0] - base),
                    )
                    .is_ok();
            }
        }
        let end = [w.spot("mallory", 1), w.spot("mallory", 2)];
        if flat
            && end[0] == start[0]
            && w.orders_of("mallory").is_empty()
            && w.spot("mallory", 3) == 0
        {
            if end[1] > start[1] {
                run.fail(&w, format!("the attacker ends with her base and {} more quote atoms after {actions} accepted actions", end[1] - start[1]), Predicate::Dominates("mallory".into()));
            }
            let cost = start[1] as f64 - end[1] as f64;
            run.note(
                "sum accepted attacker actions (episodes that ended flat)",
                actions as f64,
            );
            run.note(
                "sum quote atoms the attacker lost (episodes that ended flat)",
                cost,
            );
            run.note(
                "min quote atoms lost per 100,000 actions, the cheapest episode",
                cost * 100_000.0 / actions.max(1) as f64,
            );
            run.note("max quote atoms GAINED in an episode", -cost);
        } else {
            run.note(
                "sum episodes that could not be brought back to the starting base",
                1.0,
            );
        }
        run.end(w);
    }
}

fn sandwich(run: &mut Run) {
    while !run.done() {
        let (mut w, fee) = usual(run, &[300, 1000, 3000], 32);
        let clean_world = w.clone();
        let m = w.m.markets[&1].clone();
        let p0 = w.price(1);
        let tolerance_ppm = run.rng.pick(&[0u64, 100, 1000, 10_000, 50_000]);
        let entry = run.rng.chance(2);
        // The victim's action, as he would send it with nobody in the way.
        let sells_base = run.rng.chance(2);
        let size = run.rng.range(m.x / 1000 + 1, m.x / 20 + 2);
        let size_q = ((size as u128 * m.y as u128 / m.x as u128) as u64).max(1);
        let clean_action = match (entry, sells_base) {
            (true, true) => enter(1, size, 0, 0),
            (true, false) => enter(1, 0, size_q, 0),
            (false, true) => take(1, SELL, size, ANY_SELL, 0),
            (false, false) => take(1, BUY, size, ANY_BUY, 0),
        };
        let Ok((clean_m, clean)) = w.peek("victor", &clean_action) else {
            run.end(w);
            continue;
        };
        // What he asks for: the clean figure less his tolerance.
        let less = |v: u64| (v as u128 * (1_000_000 - tolerance_ppm) as u128 / 1_000_000) as u64;
        let (victim, floor_got, worst) = match &clean.result {
            Answer::Enter(r) => {
                let at_least = less(r.shares);
                (
                    enter(
                        1,
                        if sells_base { size } else { 0 },
                        if sells_base { 0 } else { size_q },
                        at_least,
                    ),
                    at_least,
                    None,
                )
            }
            Answer::Take(r) => {
                // A limit: his clean average price, worsened by the tolerance; all or nothing.
                let worst = if sells_base {
                    Ratio {
                        quote: less(r.quote).max(1),
                        base: r.base,
                    }
                } else {
                    Ratio {
                        quote: r.quote
                            + (r.quote as u128 * tolerance_ppm as u128 / 1_000_000) as u64,
                        base: r.base,
                    }
                };
                (
                    take(1, if sells_base { SELL } else { BUY }, size, worst, 0),
                    0,
                    Some(worst),
                )
            }
            _ => unreachable!(),
        };
        // The attacker moves the price the way the victim will, as far as
        // the victim's action still goes through with something: found by
        // trying on copies of the state.
        let front = |f: u64| {
            if sells_base {
                take(1, SELL, f, ANY_SELL, 0)
            } else {
                take(1, BUY, f, ANY_BUY, 0)
            }
        };
        let goes = |w: &World, f: u64| -> Option<u64> {
            let mut c = w.clone();
            if f > 0 {
                c.act("mallory", front(f)).ok()?;
            }
            let out = c.act("victor", victim.clone()).ok()?;
            Some(match out.result {
                Answer::Enter(r) => r.shares,
                Answer::Take(r) => r.base,
                _ => 0,
            })
        };
        let (mut lo, mut hi) = (0u64, m.x / 2);
        if goes(&w, 0).is_none() {
            run.note("sum victim actions that do not go through even alone", 1.0);
            run.end(w);
            continue;
        }
        while lo < hi {
            let mid = lo + (hi - lo + 1) / 2;
            if goes(&w, mid).is_some() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let f = if run.rng.chance(4) {
            run.rng.range(0, lo)
        } else {
            lo
        };
        let before = worth(&w.m, "mallory");
        let base_start = w.spot("mallory", 1);
        if f > 0 {
            let _ = w.act("mallory", front(f));
        }
        let v_before = [w.spot("victor", 1), w.spot("victor", 2)];
        let got = w.act("victor", victim.clone());
        let v_after = [w.spot("victor", 1), w.spot("victor", 2)];
        // The attacker goes back to the base he began with.
        for _ in 0..4 {
            let base = w.spot("mallory", 1);
            if base > base_start {
                let _ = w.act("mallory", take(1, SELL, base - base_start, ANY_SELL, 0));
            } else if base < base_start {
                let _ = w.act(
                    "mallory",
                    take(1, BUY, base_start - base, ANY_BUY, base_start - base),
                );
            }
        }
        let after = worth(&w.m, "mallory");
        let gain = change(&after, &before, &px(p0));
        match got {
            Ok(out) => {
                // 1. Never under `atLeast`, never past `worstPrice`.
                let (received, slack) = match (&out.result, &clean.result) {
                    (Answer::Enter(r), Answer::Enter(c)) => {
                        if r.shares < floor_got {
                            run.fail(
                                &w,
                                format!(
                                    "the victim asked for at least {floor_got} shares and got {}",
                                    r.shares
                                ),
                                Predicate::Whole,
                            );
                        }
                        let cm = &clean_m.markets[&1];
                        let share =
                            ((cm.x + cm.fx) as f64 * p0 + (cm.y + cm.fy) as f64) / cm.t as f64;
                        run.note("min shares over `atLeast`, in ppm of the clean figure (how tight the attacker got)", (r.shares - floor_got.min(r.shares)) as f64 * 1e6 / c.shares as f64);
                        // What the victim has now against what he would have alone,
                        // by the same meter: the attacker gets none of it from others.
                        let lost =
                            change(&worth(&clean_m, "victor"), &worth(&w.m, "victor"), &px(p0));
                        let estimate = (c.shares - floor_got) as f64 * share;
                        if tolerance_ppm == 0 {
                            run.note("max attacker gain around an entry whose `atLeast` is the clean figure, in shares' worth (a share is the unit of `atLeast`)", gain / share);
                        }
                        if estimate > 10_000.0 {
                            run.note("max victim's loss in an entry, over the shares `atLeast` gave up at the clean share value (where that is over 10,000 atoms)", lost / estimate);
                            run.note("max attacker gain in an entry, over the shares `atLeast` gave up at the clean share value (where that is over 10,000 atoms)", gain / estimate);
                        }
                        if lost > 10_000.0 {
                            run.note("max attacker gain in an entry as a share of the victim's loss against entering alone (where that is over 10,000 atoms)", gain / lost);
                        }
                        // The other holder of the pool, against the world with no attacker.
                        let (alone, now) = (worth(&clean_m, "alice"), worth(&w.m, "alice"));
                        if gain > 1000.0 * (1.0 + p0) {
                            let pc = cm.y as f64 / cm.x as f64;
                            for (label, p) in [
                                ("the price before", p0),
                                ("the pool's price after it alone", pc),
                                ("the pool's price at the end", w.price(1)),
                            ] {
                                run.note(&format!("min other pool holder's change against the entry alone, as a share of the attacker's gain (where that is over 1,000 atoms of each token), at {label}"), (change(&now, &alone, &px(p))) / gain);
                            }
                            run.note("sum entries where the other pool holder ends with less of BOTH tokens than with the entry alone", if dominates(&alone, &now) { 1.0 } else { 0.0 });
                            run.note("sum entries sandwiched with a gain", 1.0);
                        }
                        // At the pool's own price the other holder is no worse off for the attacker.
                        let pe = w.price(1);
                        let others = change(&now, &alone, &px(pe));
                        if others < -16.0 * (1.0 + pe) {
                            run.fail(&w, format!("the other holder of the pool ends {:.0} worse (quote atoms at the pool's price) than with the entry alone", -others), Predicate::Whole);
                        }
                        // What the attacker gains comes from the victim and, by the
                        // meter's price, from the other holder: never from nowhere.
                        let from_others = (change(&alone, &now, &px(p0))).max(0.0);
                        (r.shares, lost.max(0.0) + from_others)
                    }
                    (Answer::Take(r), Answer::Take(c)) => {
                        let worst = worst.unwrap();
                        // Paid or received per base, against the limit, with an atom of rounding a leg.
                        let legs = (r.levels + 2) as u128;
                        let (lhs, rhs) = (
                            r.quote as u128 * worst.base as u128,
                            r.base as u128 * worst.quote as u128,
                        );
                        let past = if sells_base {
                            lhs + legs * (worst.base as u128) < rhs
                        } else {
                            lhs > rhs + legs * worst.base as u128
                        };
                        if past {
                            run.fail(&w, format!("the victim's take traded {} base for {} quote, past its worst price {}/{}", r.base, r.quote, worst.quote, worst.base), Predicate::Whole);
                        }
                        // What the limit left open: the base he traded at his worst
                        // price, against what that same base costs (or pays) with
                        // nobody in the way.
                        let _ = c;
                        let alone = clean_world
                            .peek(
                                "victor",
                                &take(
                                    1,
                                    if sells_base { SELL } else { BUY },
                                    r.base,
                                    if sells_base { ANY_SELL } else { ANY_BUY },
                                    0,
                                ),
                            )
                            .ok()
                            .and_then(|(_, o)| answer_take(&o).cloned());
                        let at_worst = r.base as f64 * worst.quote as f64 / worst.base as f64;
                        let slack = match alone {
                            Some(a) if sells_base => a.quote as f64 - at_worst,
                            Some(a) => at_worst - a.quote as f64,
                            None => 0.0,
                        };
                        (r.base, slack.max(0.0) * (1.0 + fee as f64 / 1e6))
                    }
                    _ => unreachable!(),
                };
                // 2. The attacker's gain is within what the victim left open.
                let rounding = 16.0 * (1.0 + p0);
                if gain > slack + rounding {
                    run.fail(&w, format!("the attacker gained {gain:.0} (quote atoms at the price before); the victim's {} with a tolerance of {tolerance_ppm} ppm left {slack:.0} open", if entry { "entry and the other holders lost against the entry alone, and" } else { "worst price" }), Predicate::Whole);
                }
                if !entry {
                    run.note("max attacker gain in a take as a share of the slack the victim's worst price left (1 = all of it)", if slack > 0.0 { gain / slack } else { 0.0 });
                }
                if tolerance_ppm == 0 {
                    run.note(if entry { "max attacker gain around an entry whose `atLeast` is the clean figure (quote atoms)" } else { "max attacker gain around a take whose worst price is its clean average, as a share of what the take traded" }, if entry { gain } else { gain / (received as f64 * p0).max(1.0) });
                }
                let victim_delta = (v_after[0] as f64 - v_before[0] as f64) * p0
                    + (v_after[1] as f64 - v_before[1] as f64);
                run.note("sum sandwiches that went through", 1.0);
                run.note("min victim's spot change in a sandwiched take (quote atoms at the price before)", if entry { 0.0 } else { victim_delta });
            }
            Err(_) => {
                // The front-run was more than the search said the victim would bear: nothing of his moved.
                if v_after != v_before {
                    run.fail(
                        &w,
                        "a refused action of the victim moved his funds".into(),
                        Predicate::Whole,
                    );
                }
                run.note("sum sandwiches the victim's bound refused", 1.0);
                if gain > 0.5 {
                    run.fail(
                        &w,
                        format!("the victim was refused and the attacker still gained {gain:.0}"),
                        Predicate::Dominates("mallory".into()),
                    );
                }
            }
        }
        run.end(w);
    }
}

fn capping(run: &mut Run) {
    while !run.done() {
        let levels = run.rng.pick(&[1u32, 2, 4, 8, 32]);
        let (mut w, _fee) = usual(run, &[0, 1000, 3000], 32);
        w.act("ex", Action::SetMaxLevels { n: levels })
            .expect("the owner sets it");
        let m = w.m.markets[&1].clone();
        let buy = run.rng.chance(2);
        let at = touch(&w, 1);
        let size = run.rng.range(m.x / 100 + 1, m.x / 5 + 2);
        let clean_action = |amount: u64| {
            if buy {
                take(1, BUY, amount, ANY_BUY, 0)
            } else {
                take(1, SELL, amount, ANY_SELL, 0)
            }
        };
        let clean_world = w.clone();
        // Minimum orders on the next grid positions, more than the limit.
        let placed = levels + run.rng.below(4) as u32;
        let attacker_before = worth(&w.m, "mallory");
        let mut locked = 0.0;
        for k in 0..placed {
            let p = if buy {
                Price::at(at + 1 + k)
            } else {
                Price::at(at - 1 - k)
            };
            let least = least(p, m.bp);
            if w.act(
                "mallory",
                post(1, if buy { SELL } else { BUY }, least, ratio_of(p)),
            )
            .is_ok()
            {
                locked += least as f64 * w.price(1);
            }
        }
        let before = [w.spot("victor", 1), w.spot("victor", 2)];
        match w.act("victor", clean_action(size)) {
            Err(text) => run.fail(&w, format!("the victim's market order was refused `{text}` because of the attacker's orders"), Predicate::Whole),
            Ok(out) => {
                let r = answer_take(&out).unwrap().clone();
                let after = [w.spot("victor", 1), w.spot("victor", 2)];
                if r.levels > levels {
                    run.fail(&w, format!("the take crossed {} levels with max_levels = {levels}", r.levels), Predicate::Whole);
                }
                if out.transfers.len() > levels as usize + 3 {
                    run.fail(&w, format!("the take made {} transfers with max_levels = {levels}", out.transfers.len()), Predicate::Whole);
                }
                // Exactly the result moved, nothing else: what was not filled never left.
                let exact = if buy { after[0] == before[0] + r.base && before[1] == after[1] + r.quote + r.fee } else { before[0] == after[0] + r.base + r.fee && after[1] == before[1] + r.quote };
                if !exact {
                    run.fail(&w, format!("the victim's rows moved by other than the result {r:?}: {before:?} -> {after:?}"), Predicate::Whole);
                }
                // The base he got costs no more than from the pool alone.
                let mut alone_serves = false;
                let mut traded_quote = r.quote;
                if r.base > 0 {
                    if let Ok((_, alone)) = clean_world.peek("victor", &if buy { take(1, BUY, r.base, ANY_BUY, r.base) } else { take(1, SELL, r.base, ANY_SELL, r.base) }) {
                        let c = answer_take(&alone).unwrap();
                        alone_serves = true;
                        // Every leg rounds what is paid and its fee by at most an atom
                        // each, against the taker; there are up to 2 * levels + 1 legs.
                        // A seller who takes a bid whole hands over under one base atom
                        // more than its price says (point 6, (a)): one a level, at most
                        // at the best bid's price.
                        let atom = quote_ceil(1, Price::at(at - 1)).unwrap_or(u64::MAX >> 8);
                        let whole = if buy { 0 } else { r.levels as u64 * atom };
                        let slack = 2 * (2 * r.levels as u64 + 1) + whole;
                        let over = if buy { (r.quote + r.fee) as f64 - (c.quote + c.fee) as f64 } else { c.quote as f64 - r.quote as f64 };
                        run.note("max atoms the victim paid over the pool alone for the same base (rounding of the legs; a bid taken whole)", over);
                        if !buy {
                            run.note("max base atoms a level the seller gave over the pool alone, at the best bid's price", over / (r.levels.max(1) as f64 * atom as f64));
                        }
                        let worse = if buy { r.quote + r.fee > c.quote + c.fee + slack } else { r.quote + slack < c.quote };
                        if worse {
                            run.fail(&w, format!("with the attacker's orders the victim traded {} base for {} (+{} fee); from the pool alone it is {} (+{})", r.base, r.quote, r.fee, c.quote, c.fee), Predicate::Whole);
                        }
                    }
                }
                run.note("min share of the victim's order that was filled, in ppm", r.base as f64 * 1e6 / size as f64);
                // He sends it again: it goes on from there.
                let mut sends = 1.0;
                let mut left = size - r.base.min(size);
                while left > 0 && sends < 40.0 {
                    match w.act("victor", clean_action(left)) {
                        Ok(out) => {
                            let t = answer_take(&out).unwrap();
                            left -= t.base.min(left);
                            traded_quote += t.quote;
                        }
                        Err(_) => break,
                    }
                    sends += 1.0;
                }
                run.note("max takes the victim sent to fill his order", sends);
                run.note("max attacker orders placed per extra take forced on the victim", placed as f64 / (sends - 1.0).max(1.0));
                w.liquidate("mallory");
                let p = w.price(1);
                let gain = change(&worth(&w.m, "mallory"), &attacker_before, &px(p));
                // Where the pool alone could not serve the base (it is at its minimum,
                // or the take is larger than it may give), the orders are all there is
                // and a market order with no worst price pays what they ask.
                run.note(if alone_serves { "max attacker's result after claiming and cancelling everything, where the pool alone serves the same base (quote atoms, pool price after)" } else { "max attacker's result, in ppm of what the victim traded, where the pool alone cannot serve it (the orders are all there is)" }, if alone_serves { gain } else { gain * 1e6 / (traded_quote as f64).max(1.0) });
                run.note("max funds the attacker tied up, in quote atoms", locked);
            }
        }
        run.end(w);
    }
}

fn queue_jump(run: &mut Run) {
    while !run.done() {
        let (mut w, fee) = usual(run, &[300, 1000, 3000], 32);
        let m = w.m.markets[&1].clone();
        let at = touch(&w, 1) + 2 + run.rng.below(3) as u32;
        let p = Price::at(at);
        let unit = least(p, m.bp);
        let honest = unit * run.rng.range(1, 2000);
        let Ok(out) = w.act("bob", post(1, SELL, honest, ratio_of(p))) else {
            run.end(w);
            continue;
        };
        let Answer::Place(placed) = out.result else {
            unreachable!()
        };
        let bob = placed.order;
        // Sometimes a part of bob's order is filled first.
        if run.rng.chance(2) {
            let _ = w.act("carol", take(1, BUY, m.x, ratio_of(p), 0));
            let _ = w.act(
                "carol",
                take(1, BUY, run.rng.range(1, honest), ratio_of(p), 0),
            );
        }
        let ahead = run.rng.chance(2);
        let mine = unit * run.rng.range(1, 2000) + run.rng.below(unit);
        let bob_before = w.m.order_figures(bob);
        let jump = if ahead { Price::at(at - 1) } else { p };
        let Ok(out) = w.act("mallory", post(1, SELL, mine, ratio_of(jump))) else {
            run.end(w);
            continue;
        };
        let Answer::Place(placed) = out.result else {
            unreachable!()
        };
        let me = placed.order;
        // Joining never lowers what the earlier order can take back or claim.
        let bob_after = w.m.order_figures(bob);
        if let (Some((r0, c0)), Some((r1, c1))) = (bob_before, bob_after) {
            if r1 < r0 || c1 < c0 {
                run.fail(&w, format!("the attacker's order of {mine} lowered bob's (remaining, claimable) from ({r0}, {c0:?}) to ({r1}, {c1:?})"), Predicate::Whole);
            }
            if let Some((mine_left, _)) = w.m.order_figures(me) {
                if mine_left > mine {
                    run.fail(
                        &w,
                        format!("an order of {mine} can take back {mine_left}"),
                        Predicate::Whole,
                    );
                }
            }
        }
        // The pool is walked up to just under the lower of the two prices,
        // then a taker buys a part of what rests there.
        let _ = w.act(
            "carol",
            take(1, BUY, m.x, ratio_of(Price::at(jump.index() - 1)), 0),
        );
        let (bob_left, my_left) = (
            w.m.order_figures(bob).map_or(0, |f| f.0),
            w.m.order_figures(me).map_or(0, |f| f.0),
        );
        let want = run.rng.range(1, (bob_left + my_left).max(1));
        let quote_before = w.spot("mallory", 2);
        let filled = w
            .act("carol", take(1, BUY, want, ratio_of(p), 0))
            .ok()
            .and_then(|o| answer_take(&o).map(|t| t.base))
            .unwrap_or(0);
        let (bob_now, my_now) = (
            w.m.order_figures(bob).map_or(0, |f| f.0),
            w.m.order_figures(me).map_or(0, |f| f.0),
        );
        let (bob_sold, my_sold) = (
            bob_left - bob_now.min(bob_left),
            my_left - my_now.min(my_left),
        );
        if ahead {
            // He is filled first, and is paid his own, lower, price.
            if bob_sold > 0 && my_now > least(jump, m.bp) {
                run.fail(&w, format!("bob's order at the higher price sold {bob_sold} while {my_now} was left at the lower"), Predicate::Whole);
            }
            let _ = w.act("mallory", Action::Claim { order: me });
            let paid = w.spot("mallory", 2) - quote_before;
            let most = ex_model::math::quote_ceil(my_sold, jump).unwrap_or(u64::MAX);
            if paid > most.saturating_add(2) {
                run.fail(&w, format!("ahead by one step the attacker sold {my_sold} at {jump:?} and was paid {paid}, more than {most}"), Predicate::Whole);
            }
            // What the step costs, against the fee.
            let step_ppm = (p.m as f64 * 2f64.powi(p.x as i32)
                / (jump.m as f64 * 2f64.powi(jump.x as i32))
                - 1.0)
                * 1e6;
            run.note(
                "min price given up to go one step ahead, as multiples of the fee",
                step_ppm / fee as f64,
            );
            run.note(
                "max price given up to go one step ahead, as multiples of the fee",
                step_ppm / fee as f64,
            );
            run.note("sum jumps ahead", 1.0);
        } else if bob_sold + my_sold > 0 {
            // Pro rata by what each could take back, within an atom each.
            let _ = filled;
            let level = bob_sold + my_sold;
            let fair = level as f64 * my_left as f64 / (bob_left + my_left) as f64;
            if my_sold as f64 > fair + 2.0 {
                run.fail(&w, format!("at the same price the later order sold {my_sold} of the {level} the level sold; its pro rata part is {fair:.1}"), Predicate::Whole);
            }
            run.note(
                "max atoms a later order at the same price sold over its pro rata part",
                my_sold as f64 - fair,
            );
            run.note("sum joins at the same price (filled pro rata: there is no time priority in a level)", 1.0);
        }
        run.end(w);
    }
}

fn claim_race(run: &mut Run) {
    while !run.done() {
        let (mut w, _fee) = usual(run, &[0, 1000, 3000], 32);
        let m = w.m.markets[&1].clone();
        let p = Price::at(touch(&w, 1) + 1);
        let unit = least(p, m.bp);
        let _ = w.act("carol", take(1, BUY, m.x, ratio_of(p), 0));
        let (mut posted, mut returned) = (0u64, 0u64);
        let _ = w.act(
            "bob",
            post(1, SELL, unit * run.rng.range(1, 300), ratio_of(p)),
        );
        let quote_start = w.spot("mallory", 2);
        let (mut paid_in, mut paid_out, mut swept, mut takes) = (0u128, 0u128, 0u128, 0u64);
        let rounds = run.rng.range(5, 60);
        for round in 0..=rounds {
            let last = round == rounds;
            let mine = w.orders_of("mallory");
            let a: (&str, Action) = match run.rng.below(if last { 1 } else { 10 }) {
                0 | 1 | 2 => (
                    "carol",
                    take(
                        1,
                        BUY,
                        if last {
                            u64::MAX / 4
                        } else {
                            unit * run.rng.range(1, 200) + run.rng.below(unit)
                        },
                        ratio_of(p),
                        0,
                    ),
                ),
                3 | 4 => (
                    "mallory",
                    post(
                        1,
                        SELL,
                        unit * run.rng.range(1, 300) + run.rng.below(unit),
                        ratio_of(p),
                    ),
                ),
                5 | 6 if !mine.is_empty() => (
                    "mallory",
                    Action::Claim {
                        order: mine[run.rng.below(mine.len() as u64) as usize],
                    },
                ),
                7 if !mine.is_empty() => (
                    "mallory",
                    Action::Cancel {
                        order: mine[run.rng.below(mine.len() as u64) as usize],
                    },
                ),
                8 => ("bob", Action::Claim { order: 1 }),
                _ => (
                    "carol",
                    take(1, BUY, run.rng.range(1, unit), ratio_of(p), 0),
                ),
            };
            let base_before = w.spot("mallory", 1);
            let r = w.act(a.0, a.1.clone());
            if let Ok(out) = &r {
                for t in &out.transfers {
                    if t.to == Address::paid(1) {
                        paid_in += t.amount as u128;
                        takes += 1;
                    }
                    if t.from == Address::paid(1) {
                        if t.to == Address::pool(1) {
                            swept += t.amount as u128;
                        } else {
                            paid_out += t.amount as u128;
                        }
                    }
                }
                match &a.1 {
                    Action::PlaceLimit(o) if a.0 == "mallory" => posted += o.amount,
                    Action::Cancel { .. } | Action::Claim { .. } if a.0 == "mallory" => {
                        returned += w.spot("mallory", 1) - base_before
                    }
                    _ => {}
                }
                // The same claim again, at once: nothing more.
                if let Action::Claim { order } = &a.1 {
                    if let Ok(again) = w.act(a.0, Action::Claim { order: *order }) {
                        if !again.transfers.is_empty() {
                            run.fail(
                                &w,
                                format!("a claim of order {order} repeated at once paid again"),
                                Predicate::Whole,
                            );
                        }
                    }
                }
            }
        }
        // Everybody takes everything; then everything again.
        for who in ["mallory", "bob"] {
            let base_before = w.spot("mallory", 1);
            for id in w.orders_of(who) {
                if let Ok(out) = w.act(who, Action::Cancel { order: id }) {
                    for t in &out.transfers {
                        if t.from == Address::paid(1) {
                            if t.to == Address::pool(1) {
                                swept += t.amount as u128;
                            } else {
                                paid_out += t.amount as u128;
                            }
                        }
                    }
                }
                if w.act(who, Action::Claim { order: id }).is_ok()
                    || w.act(who, Action::Cancel { order: id }).is_ok()
                {
                    run.fail(
                        &w,
                        format!("order {id} was claimed or cancelled after it was gone"),
                        Predicate::Whole,
                    );
                }
            }
            if who == "mallory" {
                returned += w.spot("mallory", 1) - base_before;
            }
        }
        let still = w.m.ledger.balance(&Address::paid(1), 2) as u128;
        if paid_in != paid_out + swept + still {
            run.fail(&w, format!("the takers paid {paid_in} to the level; {paid_out} was claimed, {swept} swept to the pool, {still} is in PAID"), Predicate::Whole);
        }
        // The attacker's proceeds against her base sold at the level's price.
        let sold = posted - returned.min(posted);
        let got = w.spot("mallory", 2) - quote_start.min(w.spot("mallory", 2));
        let most = ex_model::math::quote_ceil(sold, p)
            .unwrap_or(u64::MAX)
            .saturating_add(takes);
        if got > most {
            run.fail(&w, format!("the attacker sold {sold} at {p:?} and was paid {got}; at most {most} ({takes} takes)"), Predicate::Dominates("mallory".into()));
        }
        run.note("max quote atoms the attacker was paid over her base sold at the level's price (rounded up)", got as f64 - ex_model::math::quote_ceil(sold, p).unwrap_or(0) as f64);
        run.note("max atoms left in PAID with no order left", still as f64);
        run.end(w);
    }
}

fn cancel_all(run: &mut Run) {
    while !run.done() {
        let (mut w, _fee) = usual(run, &[0, 1000], 32);
        let m = w.m.markets[&1].clone();
        let at = touch(&w, 1);
        let fills = run.rng.chance(2);
        let before = worth(&w.m, "mallory");
        let n = run.rng.range(1, 80);
        for _ in 0..n {
            let (side, p) = if run.rng.chance(2) {
                (SELL, Price::at(at + 1 + run.rng.below(40) as u32))
            } else {
                (BUY, Price::at(at - 1 - run.rng.below(40) as u32))
            };
            let _ = w.act(
                "mallory",
                post(1, side, least(p, m.bp) * run.rng.range(1, 30), ratio_of(p)),
            );
        }
        if fills {
            for _ in 0..run.rng.below(6) {
                let a = if run.rng.chance(2) {
                    take(1, BUY, run.rng.range(1, m.x / 50 + 1), ANY_BUY, 0)
                } else {
                    take(1, SELL, run.rng.range(1, m.x / 50 + 1), ANY_SELL, 0)
                };
                let _ = w.act("carol", a);
            }
        }
        loop {
            let open = w.orders_of("mallory").len();
            match w.act("mallory", Action::CancelAll { market: 1 }) {
                Ok(out) => {
                    let Answer::CancelAll(said) = out.result else {
                        unreachable!()
                    };
                    let removed = said.cancelled;
                    let gone = open - w.orders_of("mallory").len();
                    if removed as usize != open.min(32) || gone != removed as usize {
                        run.fail(&w, format!("cancelAll with {open} open orders answered {removed} and removed {gone}"), Predicate::Whole);
                    }
                    // (Every order here is mallory's and of market 1: `more` says a 33rd was there.)
                    if said.more != (open > 32) {
                        run.fail(
                            &w,
                            format!(
                                "cancelAll with {open} open orders answered more = {}",
                                said.more
                            ),
                            Predicate::Whole,
                        );
                    }
                    if out.transfers.len() > 96 || out.events.len() > 67 {
                        run.fail(
                            &w,
                            format!(
                                "cancelAll made {} transfers and {} events",
                                out.transfers.len(),
                                out.events.len()
                            ),
                            Predicate::Whole,
                        );
                    }
                    run.note("max transfers of one cancelAll", out.transfers.len() as f64);
                    run.note("max events of one cancelAll", out.events.len() as f64);
                }
                Err(text) => {
                    if open > 0 || text != "nothing done" {
                        run.fail(
                            &w,
                            format!("cancelAll with {open} open orders was refused `{text}`"),
                            Predicate::Whole,
                        );
                    }
                    break;
                }
            }
            if run.finding.is_some() {
                break;
            }
        }
        let after = worth(&w.m, "mallory");
        if !fills && after != before {
            run.fail(&w, format!("with no fills, placing and cancelling changed the attacker's holdings from {before:?} to {after:?}"), Predicate::Whole);
        }
        run.end(w);
    }
}

fn fee_evasion(run: &mut Run) {
    while !run.done() {
        let (mut w, fee) = usual(run, &[300, 1000, 3000, 100_000], 32);
        let m = w.m.markets[&1].clone();
        let p0 = w.price(1);
        let sell = run.rng.range(m.x / 100_000 + 1, m.x / 50 + 2);
        if run.rng.chance(2) {
            // Instead of a take: one token in, everything out.
            let start = [w.spot("mallory", 1), w.spot("mallory", 2)];
            let Ok(out) = w.act("mallory", enter(1, sell * 2, 0, 0)) else {
                run.end(w);
                continue;
            };
            let Answer::Enter(r) = out.result else {
                unreachable!()
            };
            let alone = w.clone();
            let _ = w.act("mallory", exit(1, r.shares));
            let (gave, got) = (
                start[0] - w.spot("mallory", 1),
                w.spot("mallory", 2) - start[1],
            );
            let sold = r.sold.base;
            // The same base sold by a take, from the state before the entry.
            let mut twin = World::from_setup(alone.setup.clone(), run.faults, false);
            for (_, who, a) in &alone.steps[..alone.steps.len() - 1] {
                let _ = twin.act(who, a.clone());
            }
            if let Ok(t) = twin.act("mallory", take(1, SELL, sold, ANY_SELL, 0)) {
                let t = answer_take(&t).unwrap();
                if gave + 4 < sold + t.fee || got > t.quote + 4 {
                    run.fail(&w, format!("entering and leaving gave up {gave} base for {got} quote; a take of the {sold} it sold gives up {} for {}", sold + t.fee, t.quote), Predicate::Whole);
                }
                run.note(
                    "min base atoms the round trip gave up over the take's",
                    gave as f64 - (sold + t.fee) as f64,
                );
                run.note(
                    "max quote atoms the round trip got over the take's",
                    got as f64 - t.quote as f64,
                );
            }
        } else {
            // Around his own take: in with k times the pool, take, out.
            let (kn, kd) = run.rng.pick(&[(1u64, 10u64), (1, 1), (5, 1), (50, 1)]);
            let before = worth(&w.m, "mallory");
            let (a, b) = (
                (m.x as u128 * kn as u128 / kd as u128) as u64,
                (m.y as u128 * kn as u128 / kd as u128) as u64,
            );
            let Ok(out) = w.act("mallory", enter(1, a, b, 0)) else {
                run.end(w);
                continue;
            };
            let Answer::Enter(r) = out.result else {
                unreachable!()
            };
            let f = r.shares as f64 / w.m.markets[&1].t as f64;
            let taken = w.act("mallory", take(1, SELL, sell, ANY_SELL, 0));
            let _ = w.act("mallory", exit(1, r.shares));
            if let Ok(t) = taken {
                let t = answer_take(&t).unwrap();
                let after = worth(&w.m, "mallory");
                let lost = change(&before, &after, &px(p0));
                let fee_value = t.fee as f64 * p0;
                let least = (1.0 - f) * fee_value - 8.0 * (1.0 + p0);
                if lost < least {
                    run.fail(&w, format!("with {:.4} of the pool the trader lost {lost:.0} on a take whose fee was {fee_value:.0}; at least {least:.0}", f), Predicate::Whole);
                }
                run.note("min share of his own take's fee the trader still paid, holding f of the pool: (loss / fee) / (1 - f)", if fee_value > 16.0 * (1.0 + p0) { lost / fee_value / (1.0 - f) } else { f64::MAX });
                run.note("max share of the pool held during his own take", f);
                run.note(
                    "min loss as a share of the fee, at the largest pool share",
                    if kn == 50 && fee_value > 1000.0 {
                        lost / fee_value
                    } else {
                        f64::MAX
                    },
                );
                let _ = fee;
            }
        }
        run.end(w);
    }
}

/// A printed price as a number.
fn shown(p: Px) -> f64 {
    p.m as f64 * 2f64.powi(p.x as i32)
}

/// One print by mallory (with mallet's help) on a copy of `w`, and what it
/// cost the two together once mallet's orders are cancelled and mallory has
/// traded back to the base the two had: `(px printed, the pool's price
/// right after the print, the cost in quote atoms at the first price)`.
fn print_cost(w: &World, first: &[(&str, Action)], the_take: Action) -> Option<(Px, f64, f64)> {
    let mut c = w.clone();
    let p = c.price(1);
    let both = |c: &World| {
        let mut h = worth(&c.m, "mallory");
        for (t, v) in worth(&c.m, "mallet") {
            *h.entry(t).or_insert(0) += v;
        }
        h
    };
    let base = |c: &World| c.spot("mallory", 1) + c.spot("mallet", 1);
    let (v, b) = (both(&c), base(&c));
    for (who, a) in first {
        c.act(who, a.clone()).ok()?;
    }
    let out = c.act("mallory", the_take).ok()?;
    let said = out.events.iter().find_map(|e| {
        if let Event::Traded { px, .. } = e {
            Some(*px)
        } else {
            None
        }
    })?;
    if c.m.markets[&1].last != Some(said) {
        return None;
    }
    let after = c.price(1);
    c.liquidate("mallet");
    let have = base(&c);
    if have > b {
        let _ = c.act("mallory", take(1, SELL, have - b, ANY_SELL, 0));
    }
    let have = base(&c);
    if have < b {
        let _ = c.act("mallory", take(1, BUY, b - have, ANY_BUY, 0));
    }
    Some((said, after, change(&v, &both(&c), &px(p))))
}

/// How far a printed price may stand from the pool's price right after the
/// print before it is "far": more than this part. A level's grid price and
/// the pool that was walked to it differ by rounding only.
const FAR: f64 = 0.01;

fn tape(run: &mut Run) {
    while !run.done() {
        // One world in four has a pool of one base atom, of a few, or of a
        // few hundred (N6): a buy finds nothing in the pool, or moves it by
        // much for each atom.
        let at_floor = run.rng.chance(4);
        let (mut w, fee) = if at_floor {
            let bp = run.rng.pick(&[0u8, 4, 4, 8]);
            let qp = run.rng.pick(&[0u8, 4, 8]);
            let mut funds = vec![];
            for who in PEOPLE {
                funds.push((who, 1, RICH));
                funds.push((who, 2, RICH));
            }
            let mut w = run.world(&[(1, bp), (2, qp)], &funds, 32);
            let x = MIN_RESERVE + run.rng.pick(&[0, 0, 1, 3, 20, 150, 1000]);
            let (num, den) =
                run.rng
                    .pick(&[(1u64, 100u64), (37, 100), (1, 1), (100, 1), (2500, 1)]);
            let y = ((x as u128 * num as u128 / den as u128) as u64).max(4096);
            let fee = run.rng.pick(&[300u32, 1000, 3000]);
            w.act("alice", create(1, 2, x, y, fee))
                .expect("a market of a few atoms");
            (w, fee)
        } else {
            usual(run, &[300, 1000, 3000], 32)
        };
        let m = w.m.markets[&1].clone();
        let p = w.price(1);
        // The bound: moving `last` by d costs at least what moving the pool
        // (or filling the levels) to d costs. The reference is the walk: the
        // smallest buy after which the pool's own price, and with it px, is
        // the target.
        let target_ppm = run.rng.pick(&[10_000u64, 50_000, 100_000]);
        let wanted = p * (1.0 + target_ppm as f64 / 1e6);
        let room = m.x - MIN_RESERVE;
        let (mut lo, mut hi) = (1u64, (m.x / 2).min(room).max(1));
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if print_cost(&w, &[], take(1, BUY, mid, ANY_BUY, 0))
                .is_some_and(|(last, _, _)| shown(last) >= wanted)
            {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let walk = print_cost(&w, &[], take(1, BUY, lo, ANY_BUY, 0))
            .filter(|(last, _, _)| shown(*last) >= wanted);
        if let Some((_, _, walk_cost)) = walk {
            // Walking costs at least the fee on the volume walked.
            let floor = lo as f64 * p * fee as f64 / 1e6;
            run.note("min cost of walking the pool to print the price, as multiples of the fee on that volume", walk_cost / floor.max(1e-9));
            if walk_cost < floor - 8.0 * (1.0 + p) {
                run.fail(&w, format!("walking the pool to print a last price of {wanted:.4} from {p:.4} cost {walk_cost:.0}; the fee on that volume is {floor:.0}"), Predicate::Whole);
            }
        }
        // Small takes: a few atoms, and around the least order at the pool's
        // price. None may print the target for less than the walk, and none
        // may print a price far from where it left the pool.
        let unit = min_base(Price::at(touch(&w, 1)), m.bp) as u64;
        for d in [
            1u64,
            2,
            3,
            5,
            8,
            16,
            32,
            64,
            unit / 2,
            unit,
            unit + 1,
            2 * unit,
            4 * unit,
        ] {
            if d == 0 {
                continue;
            }
            let Some((last, after, cost)) = print_cost(&w, &[], take(1, BUY, d, ANY_BUY, 0)) else {
                continue;
            };
            let last = shown(last);
            run.note(
                "max price printed by a small take, over the pool's price after it",
                last / after,
            );
            let cheaper = walk.is_some_and(|(_, _, walk_cost)| {
                last >= wanted && d < lo && cost < walk_cost - 8.0 * (1.0 + p)
            });
            if (last / after - 1.0).abs() > FAR || cheaper {
                let mut trace = w.clone();
                let _ = trace.act("mallory", take(1, BUY, d, ANY_BUY, 0));
                run.steps += 1;
                run.fail(&trace, format!("a take of {d} base atoms set the last price to {last:.6} with the pool at {p:.6} before and {after:.6} after it, for {cost:.1} quote atoms"), Predicate::Whole);
            }
        }
        // One's own far level: mallet posts the least ask some grid steps
        // over the pool, mallory buys up to it. Tried with the least order
        // alone and with the walk to that price and the least order.
        let far = run.rng.pick(&[2u32, 8, 40, 200, 512, 2048]);
        let at = Price::at((touch(&w, 1) + far).min(Price { m: M_MAX, x: X_MAX }.index()));
        let size = least(at, m.bp);
        let level = shown(Px::of_grid(at));
        // What moving the POOL to that price costs (None: no buy moves it there).
        let (mut lo, mut hi) = (1u64, room.max(1));
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if print_cost(&w, &[], take(1, BUY, mid, ANY_BUY, 0))
                .is_some_and(|(_, after, _)| after >= level * (1.0 - FAR))
            {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let moved = print_cost(&w, &[], take(1, BUY, lo, ANY_BUY, 0))
            .filter(|(_, after, _)| *after >= level * (1.0 - FAR))
            .map(|(_, _, cost)| cost);
        let posted = [("mallet", post(1, SELL, size, ratio_of(at)))];
        for amount in [size, size + room.min(lo), size + room] {
            let the_take = take(1, BUY, amount, ratio_of(at), 0);
            let Some((last, after, cost)) = print_cost(&w, &posted, the_take.clone()) else {
                continue;
            };
            if last != Px::of_grid(at) {
                continue;
            }
            run.note("sum prints at one's own level", 1.0);
            run.note(
                "max a print at one's own level stood over the pool's price after it",
                level / after,
            );
            if let Some(moved) = moved {
                run.note(
                    "min cost of a print at one's own level, as a share of moving the pool there",
                    if moved > 64.0 * (1.0 + p) {
                        cost / moved
                    } else {
                        f64::MAX
                    },
                );
            }
            let cheap = moved.is_some_and(|moved| {
                cost < moved - 8.0 * (1.0 + p) - 2.0 * size as f64 * level * fee as f64 / 1e6
            });
            if level / after - 1.0 > FAR || cheap {
                let class = if room == 0 {
                    "of one base atom"
                } else if m.x <= 4 {
                    "of at most 4 base atoms"
                } else if m.x <= 200 {
                    "of at most 200 base atoms"
                } else {
                    "of over 200 base atoms"
                };
                run.note(
                    &format!("sum far or cheap prints at one's own level, the pool {class}"),
                    1.0,
                );
                run.note(
                    &format!(
                        "max a far print stood over the pool's price after it, the pool {class}"
                    ),
                    level / after,
                );
                run.note(
                    &format!("min cost of a far print in quote atoms, the pool {class}"),
                    cost,
                );
                run.note(
                    &format!(
                        "min cost of a far print as a share of the pool's worth, the pool {class}"
                    ),
                    cost / (2.0 * m.y as f64),
                );
                let mut trace = w.clone();
                let _ = trace.act("mallet", posted[0].1.clone());
                let _ = trace.act("mallory", the_take);
                run.steps += 2;
                let pool = match moved {
                    Some(moved) => format!("moving the pool there costs {moved:.0}"),
                    None if room == 0 => {
                        "no buy moves the pool there (it holds one base atom)".to_string()
                    }
                    None => format!(
                        "no buy moves the pool to within 1% of it (it holds {} base atoms)",
                        m.x
                    ),
                };
                run.fail(&trace, format!("one's own level printed a last price of {level:.6} with the pool at {p:.6} before and {after:.6} after it (+{:.1}%), a take of {amount} base atoms, for {cost:.1} quote atoms; {pool}", (level / after - 1.0) * 100.0), Predicate::Whole);
                break;
            }
        }
        // The tape says what was traded, and a take filled by the pool
        // alone prints the pool's price after it.
        for _ in 0..12 {
            let size = if run.rng.chance(3) {
                run.rng.range(1, 64)
            } else {
                run.rng.range(1, m.x / 20 + 2)
            };
            let buy = run.rng.chance(2);
            let quote_before = w.spot("mallory", 2);
            if let Ok(out) = w.act(
                "mallory",
                if buy {
                    take(1, BUY, size, ANY_BUY, 0)
                } else {
                    take(1, SELL, size, ANY_SELL, 0)
                },
            ) {
                let r = answer_take(&out).unwrap().clone();
                let said = out.events.iter().find_map(|e| {
                    if let Event::Traded {
                        base, quote, fee, ..
                    } = e
                    {
                        Some((*base, *quote, *fee))
                    } else {
                        None
                    }
                });
                let moved = if buy {
                    quote_before - w.spot("mallory", 2)
                } else {
                    w.spot("mallory", 2) - quote_before
                };
                let truth = if buy { moved - r.fee } else { moved };
                if said != Some((r.base, truth, r.fee)) {
                    run.fail(&w, format!("the tape says {said:?}; {} base was traded for {truth} quote with a fee of {}", r.base, r.fee), Predicate::Whole);
                }
                let printed = out.events.iter().find_map(|e| {
                    if let Event::Traded { px, .. } = e {
                        Some(*px)
                    } else {
                        None
                    }
                });
                let pool = &w.m.markets[&1];
                if printed.is_some()
                    && (printed != Some(Px::of_pool(pool.x, pool.y)) || pool.last != printed)
                {
                    run.fail(&w, format!("a take of {size} from the pool alone printed {printed:?}, the market's last price is {:?}, and the pool stands at {:?}", pool.last, Px::of_pool(pool.x, pool.y)), Predicate::Whole);
                }
            }
        }
        run.end(w);
    }
}

fn exhaustion(run: &mut Run) {
    while !run.done() {
        let levels = run.rng.pick(&[2u32, 8, 32]);
        let (mut w, _fee) = usual(run, &[0, 1000], 32);
        w.act("ex", Action::SetMaxLevels { n: levels })
            .expect("the owner sets it");
        let m = w.m.markets[&1].clone();
        let n = run.rng.range(50, 300);
        for _ in 0..n {
            let at = touch(&w, 1);
            let who = run
                .rng
                .pick(&["mallory", "mallory", "mallory", "victor", "carol"]);
            let attacker = who == "mallory";
            let a = match run.rng.below(if attacker { 6 } else { 12 }) {
                // The attacker: as many small rows as funds allow, on every side.
                0 | 1 | 2 => {
                    let p = Price::at(at + 1 + run.rng.below(2 * levels as u64) as u32);
                    post(1, SELL, least(p, m.bp), ratio_of(p))
                }
                3 | 4 => {
                    let p = Price::at(at - 1 - run.rng.below(2 * levels as u64) as u32);
                    post(1, BUY, least(p, m.bp), ratio_of(p))
                }
                5 => Action::CancelAll { market: 1 },
                6 | 7 => take(1, BUY, run.rng.range(1, m.x / 10), ANY_BUY, 0),
                8 | 9 => take(1, SELL, run.rng.range(1, m.x / 10), ANY_SELL, 0),
                10 => enter(1, run.rng.range(0, m.x / 10), run.rng.range(0, m.y / 10), 0),
                _ => place(
                    1,
                    run.rng.below(2) as u8,
                    run.rng.range(1, m.x / 10),
                    if run.rng.chance(2) { ANY_BUY } else { ANY_SELL },
                    0,
                ),
            };
            let before = w.m.clone();
            let Ok(out) = w.act(who, a.clone()) else {
                continue;
            };
            let (t, e) = (out.transfers.len(), out.events.len());
            let l = levels as usize;
            let (most_t, most_e, kind) = match &a {
                Action::CancelAll { .. } => (96, 67, "cancelAll"),
                Action::PlaceLimit(_) => (l + 4, l + 6, "placeLimit"),
                // The levels, PAID, a deposit a token, the shares.
                Action::EnterPool { .. } => (l + 4, l + 6, "enterPool"),
                _ => (l + 3, l + 6, "take"),
            };
            if t > most_t || e > most_e {
                run.fail(&w, format!("{kind} with max_levels = {levels} made {t} transfers and {e} events (at most {most_t} and {most_e})"), Predicate::Whole);
            }
            let grew = rows(&w.m) as i64 - rows(&before) as i64;
            if grew > 6 {
                run.fail(
                    &w,
                    format!("{kind} stored {grew} new rows"),
                    Predicate::Whole,
                );
            }
            run.note(
                &format!("max transfers of one {kind}, over max_levels"),
                t as f64 - l as f64,
            );
            run.note(
                &format!("max events of one {kind}, over max_levels"),
                e as f64 - l as f64,
            );
            run.note(
                &format!("max rows written by one {kind}, over max_levels"),
                rows_written(&before, &w.m) as f64 - l as f64,
            );
            if attacker {
                run.note("max stored rows one attacker action added", grew as f64);
            } else if kind != "cancelAll" {
                // What a victim's action wrote that is the attacker's.
                let mine = w.m.orders.values().filter(|o| o.owner == "mallory").count();
                let _ = mine;
                let foreign =
                    w.m.levels
                        .iter()
                        .map(|(k, lv)| {
                            lv.gens
                                .iter()
                                .filter(|(g, gen)| {
                                    before.levels.get(k).and_then(|x| x.gens.get(g)) != Some(gen)
                                })
                                .count()
                        })
                        .sum::<usize>();
                run.note("max generations a victim's action wrote, over max_levels (the sender is billed for them)", foreign as f64 - l as f64);
            }
            run.note(
                "max open orders of one account (no rule bounds them)",
                w.orders_of("mallory").len() as f64,
            );
        }
        run.end(w);
    }
}

/// A random action of anybody, of every kind, around the market's price.
/// A sell that takes the best bid of `market` ONE ATOM SHORT OF WHOLE: the
/// pool down to where the bid takes over, then the most base the bid's
/// quote pays for in full. (Point 6, (a): with one atom more the bid is
/// taken whole and nothing is left of it; before, any sell through a bid
/// left it such atoms.) What it leaves the level is fewer quote atoms than
/// a base atom costs, so the level is closed with them: the atoms E5 sweeps
/// once its orders have gone.
fn one_under(w: &World, market: u32) -> Option<Action> {
    let (key, g) = w.m.best(market, BID)?;
    let p = Price::from_rank(key.2);
    let r = w.m.levels[&key].gens[&g].r;
    let level = max_base(r, p);
    if level == 0 || all_base(r, p) == Some(level) {
        // It cannot buy, or its quote divides: nothing would be left.
        return None;
    }
    let m = &w.m.markets[&market];
    let pool = sell_room(m.x, m.y, m.k, p, Faults::NONE);
    Some(take(market, SELL, pool.checked_add(level)?, ANY_SELL, 0))
}

fn anything(run: &mut Run, w: &World, who: &str, market: u32) -> Action {
    let Some(m) = w.m.markets.get(&market).cloned() else {
        return Action::Open { token: 1 };
    };
    let at = touch(w, market);
    let amount = |run: &mut Run| match run.rng.below(8) {
        0 => run.rng.range(0, 3),
        1 => run.rng.range(1, m.x.max(2)),
        _ => run.rng.range(1, m.x / 50 + 2),
    };
    let near = |run: &mut Run, up: bool| {
        let k = run.rng.below(6) as u32;
        // Held to the grid: a pool may stand at its bottom (N6).
        Price::at(if up {
            (at + 1 + k).min(PRICES - 1)
        } else {
            at.saturating_sub(1 + k)
        })
    };
    let mine = w.orders_of(who);
    match run.rng.below(16) {
        0 | 1 => take(
            market,
            BUY,
            amount(run),
            if run.rng.chance(2) {
                ANY_BUY
            } else {
                ratio_of(near(run, true))
            },
            0,
        ),
        2 | 3 => {
            // One in four of them stops one atom short of taking the best
            // bid whole ([`one_under`]).
            if let Some(a) = one_under(w, market).filter(|_| run.rng.chance(4)) {
                return a;
            }
            take(
                market,
                SELL,
                amount(run),
                if run.rng.chance(2) {
                    ANY_SELL
                } else {
                    ratio_of(near(run, false))
                },
                0,
            )
        }
        4 | 5 => {
            let p = near(run, true);
            place(
                market,
                SELL,
                least(p, m.bp) * run.rng.range(1, 40) + run.rng.below(3),
                ratio_of(p),
                run.rng.below(2) as u8,
            )
        }
        6 | 7 => {
            let p = near(run, false);
            place(
                market,
                BUY,
                least(p, m.bp) * run.rng.range(1, 40) + run.rng.below(3),
                ratio_of(p),
                run.rng.below(2) as u8,
            )
        }
        8 | 9 if !mine.is_empty() => Action::Claim {
            order: mine[run.rng.below(mine.len() as u64) as usize],
        },
        10 if !mine.is_empty() => Action::Cancel {
            order: mine[run.rng.below(mine.len() as u64) as usize],
        },
        11 => Action::CancelAll { market },
        12 => enter(market, amount(run), 0, 0),
        // (`max(1)`: only a planted fault empties a reserve.)
        13 => enter(
            market,
            0,
            (amount(run) as u128 * m.y as u128 / m.x.max(1) as u128) as u64,
            0,
        ),
        14 => enter(
            market,
            amount(run),
            (amount(run) as u128 * m.y as u128 / m.x.max(1) as u128) as u64,
            0,
        ),
        _ => exit(market, run.rng.range(1, w.spot(who, m.share_token).max(1))),
    }
}

fn dust(run: &mut Run) {
    while !run.done() {
        let (mut w, _fee) = usual(run, &[0, 1000, 3000], run.rng.clone().pick(&[2u32, 32]));
        if run.rng.chance(2) {
            // The short way: a few orders at one price, partly filled by a few odd takes, cancelled.
            let m = w.m.markets[&1].clone();
            let sell = run.rng.chance(2);
            let at = touch(&w, 1);
            let p = if sell {
                Price::at(at + 1 + run.rng.below(3) as u32)
            } else {
                Price::at(at - 1 - run.rng.below(3) as u32)
            };
            let mut size = 0;
            for who in ["mallory", "mallet", "bob"]
                .iter()
                .take(run.rng.range(1, 3) as usize)
            {
                let one = least(p, m.bp) * run.rng.range(1, 50) + run.rng.below(7);
                if w.act(
                    who,
                    post(1, if sell { SELL } else { BUY }, one, ratio_of(p)),
                )
                .is_ok()
                {
                    size += one;
                }
            }
            let _ = w.act(
                "carol",
                if sell {
                    take(1, BUY, m.x, ratio_of(Price::at(p.index() - 1)), 0)
                } else {
                    take(1, SELL, m.x, ratio_of(Price::at(p.index() + 1)), 0)
                },
            );
            for _ in 0..run.rng.range(1, 4) {
                let part = run.rng.range(1, (size / 3).max(1));
                let _ = w.act(
                    "carol",
                    if sell {
                        take(1, BUY, part, ratio_of(p), 0)
                    } else {
                        take(1, SELL, part, ratio_of(p), 0)
                    },
                );
            }
            // And for bids, as often as not, the sell that stops one atom
            // short of the whole: the level is left atoms it cannot buy with.
            if !sell && run.rng.chance(2) {
                if let Some(a) = one_under(&w, 1) {
                    let _ = w.act("carol", a);
                }
            }
        } else {
            let n = run.rng.range(20, 400);
            for _ in 0..n {
                let who = run
                    .rng
                    .pick(&["mallory", "mallet", "bob", "carol", "victor"]);
                let a = anything(run, &w, who, 1);
                let _ = w.act(who, a);
            }
        }
        // Everybody cancels and claims everything.
        for who in PEOPLE {
            for id in w.orders_of(who) {
                let _ = w.act(who, Action::Cancel { order: id });
            }
        }
        if !w.m.orders.is_empty() {
            run.fail(
                &w,
                format!("{} orders could not be cancelled", w.m.orders.len()),
                Predicate::Whole,
            );
        }
        let (mut in_levels, mut in_paid) = (0u128, 0u128);
        for ((a, _), row) in &w.m.ledger.rows {
            match a.kind {
                19 => in_levels += row.amount as u128,
                22 => in_paid += row.amount as u128,
                _ => {}
            }
        }
        let generations: usize = w.m.levels.values().map(|l| l.gens.len()).sum();
        run.note(
            "max atoms left in LEVEL rows with no order left",
            in_levels as f64,
        );
        run.note(
            "max atoms left in PAID rows with no order left",
            in_paid as f64,
        );
        run.note(
            "max generations still stored with no order left",
            generations as f64,
        );
        if in_levels > 0 {
            run.fail(
                &w,
                format!("{in_levels} atoms are left in LEVEL rows after every order was cancelled"),
                Predicate::Whole,
            );
        } else if in_paid == 0 && generations > 0 {
            run.fail(&w, format!("{generations} generations are still stored after every order was cancelled and claimed"), Predicate::Whole);
        } else if in_paid > 0 {
            run.fail(&w, format!("{in_paid} atoms are left in PAID rows after every order was cancelled and claimed ({generations} generations are still stored)"), Predicate::Dust);
        }
        run.end(w);
    }
}

fn precision(run: &mut Run) {
    while !run.done() {
        let (bp, qp) = run.rng.pick(&[(0u8, 8u8), (8, 0), (0, 0), (8, 8)]);
        // One token with nearly all a u64 can hold, most of it the attacker's.
        let big = u64::MAX - 5_000_000_000_000_000;
        let near_max = run.rng.pick(&[1u32, 2, 0]);
        let mut funds = vec![];
        for token in [1u32, 2] {
            for who in ["alice", "bob", "carol", "probe"] {
                funds.push((who, token, RICH));
            }
            funds.push(("mallory", token, if token == near_max { big } else { RICH }));
        }
        let mut w = run.world(&[(1, bp), (2, qp)], &funds, 32);
        // One world in four is a pool of a few atoms (N6).
        let x = run.rng.pick(&[1, unit(bp), unit(bp), unit(bp)]) * run.rng.range(1, 1000);
        let bits = run.rng.range(12, 50);
        let least = run.rng.pick(&[1, 2048, 2048, 2048]);
        let y = run.rng.range(least, 1 << bits);
        if w.act(
            "alice",
            create(1, 2, x, y, run.rng.pick(&[0u32, 1000, 100_000])),
        )
        .is_err()
        {
            run.end(w);
            continue;
        }
        let n = run.rng.range(20, 300);
        for _ in 0..n {
            let who = run.rng.pick(&["mallory", "mallory", "bob", "carol"]);
            let m = w.m.markets[&1].clone();
            // The attacker also reaches for the largest amounts there are.
            let a = if who == "mallory" && run.rng.chance(3) {
                let huge =
                    w.spot("mallory", if near_max == 2 { 2 } else { 1 }) / run.rng.range(1, 4);
                let (book, fills) = if near_max == 2 {
                    (BID, SELL)
                } else {
                    (ASK, BUY)
                };
                let best =
                    w.m.best(1, book)
                        .map(|(key, g)| (Price::from_rank(key.2), w.m.levels[&key].gens[&g].r));
                if let Some((key, g)) = w.m.best(1, book) {
                    let gen = &w.m.levels[&key].gens[&g];
                    run.note("max bits of the product a join of the attacker's largest order needs (128 do not hold it past 128)", (huge.min(u64::MAX / 2) as f64).log2() + (gen.s as f64).log2());
                    run.note("max shares over funds of a level the attacker could join (65,536 closes it)", gen.s as f64 / gen.r as f64);
                }
                if let (Some((p, r)), true) = (best, run.rng.chance(3)) {
                    // Somebody takes most of the largest level, so that the next
                    // order joins a generation with few funds and many shares.
                    let holds = if book == BID { max_base(r, p) } else { r };
                    let _ = w.act(
                        "bob",
                        take(
                            1,
                            fills,
                            holds - (holds >> run.rng.range(1, 15)),
                            ratio_of(p),
                            0,
                        ),
                    );
                }
                match run.rng.below(9) {
                    2 | 3 | 6 | 7 | 8 if best.is_some() => {
                        let p = best.unwrap().0;
                        post(
                            1,
                            if book == BID { BUY } else { SELL },
                            huge.min(u64::MAX / 2),
                            ratio_of(p),
                        )
                    }
                    0 => enter(
                        1,
                        if near_max == 1 { huge } else { 0 },
                        if near_max == 2 { huge } else { 0 },
                        0,
                    ),
                    1 => take(
                        1,
                        if near_max == 2 { BUY } else { SELL },
                        huge,
                        if near_max == 2 { ANY_BUY } else { ANY_SELL },
                        0,
                    ),
                    2 => {
                        let p =
                            Price::at(touch(&w, 1) + 1 + run.rng.pick(&[0u32, 0, 1, 2, 700, 1999]));
                        post(1, SELL, huge, ratio_of(p))
                    }
                    3 => {
                        let p = Price::at(
                            touch(&w, 1)
                                .saturating_sub(1 + run.rng.pick(&[0u32, 0, 1, 2, 700, 1999])),
                        );
                        post(1, BUY, huge.min(u64::MAX / 2), ratio_of(p))
                    }
                    4 => exit(1, w.spot("mallory", m.share_token)),
                    5 => take(
                        1,
                        run.rng.below(2) as u8,
                        u64::MAX,
                        if run.rng.chance(2) { ANY_BUY } else { ANY_SELL },
                        0,
                    ),
                    _ => {
                        let p = Price::at(touch(&w, 1) + 1);
                        post(1, SELL, huge, ratio_of(p))
                    }
                }
            } else {
                anything(run, &w, who, 1)
            };
            // What every resting order could take back, before and after.
            let before: Vec<(u64, u64)> =
                w.m.orders
                    .keys()
                    .filter_map(|id| w.m.order_figures(*id).map(|f| (*id, f.0)))
                    .collect();
            let buys = match &a {
                Action::PlaceLimit(o) => Some(o.side == BUY),
                _ => None,
            };
            if let Ok(out) = w.act(who, a) {
                if let (Answer::Place(r), Some(buys)) = (&out.result, buys) {
                    if r.rested > 0 && r.base == 0 {
                        // A bid holds the quote of what rested, at its price.
                        let holds = if buys {
                            quote_ceil(r.rested, r.rests_at.unwrap()).unwrap_or(u64::MAX)
                        } else {
                            r.rested
                        };
                        let mine = w.m.order_figures(r.order).map_or(0, |f| f.0);
                        if mine > holds || mine + 2 < holds {
                            run.fail(&w, format!("an order that rested {} ({holds} atoms in its level) can take back {mine}", r.rested), Predicate::Whole);
                        }
                        for (id, was) in &before {
                            let now = w.m.order_figures(*id).map_or(0, |f| f.0);
                            // The joiner's shares are rounded down: the others may gain its atom.
                            run.note("max atoms another order's take-back rose when an order joined its level", (now as i128 - *was as i128) as f64);
                            if now < *was || now > *was + 2 {
                                run.fail(&w, format!("an order placed by {who} changed what order {id} can take back from {was} to {now}"), Predicate::Whole);
                            }
                        }
                    }
                }
            }
            if let Some(text) = probe_overflow(&w) {
                run.fail(&w, text, Predicate::ProbeOverflow);
                break;
            }
        }
        run.end(w);
    }
}

fn stacked(run: &mut Run) {
    while !run.done() {
        // World A: market 1 on (1, 2) gives share token 3; market 2 on
        // (3, 2) gives 4; market 3 on (4, 3) gives 5. World B, the twin:
        // token 3 is a plain token held in the same amounts, and its
        // markets 1 on (3, 2) and 2 on (4, 3) are A's markets 2 and 3.
        let bp = run.rng.pick(&[0u8, 4, 8]);
        let people = ["alice", "bob", "mallory"];
        let mut funds = vec![];
        for who in people {
            funds.push((who, 1, RICH));
            funds.push((who, 2, RICH));
        }
        let mut a = run.world(&[(1, bp), (2, 4)], &funds, 32);
        let x = unit(bp) * 1_000_000;
        a.act("alice", create(1, 2, x, x, 1000)).expect("market 1");
        for who in ["bob", "mallory"] {
            a.act(who, enter(1, x / 2, x / 2, 0))
                .expect("shares of market 1");
        }
        let mut twin_funds = funds.clone();
        for who in people {
            twin_funds.push((who, 3, a.spot(who, 3)));
        }
        let mut b = World::new(
            &[(1, bp), (2, 4), (3, bp)],
            &twin_funds,
            32,
            Faults::NONE,
            run.check,
        );
        let unit = unit(bp);
        let fee = run.rng.pick(&[0u32, 1000, 3000]);
        let first = (
            create(
                3,
                2,
                unit * run.rng.range(1, 2000),
                run.rng.range(4096, 1 << 30),
                fee,
            ),
            "alice",
        );
        let both = |a: &mut World,
                    b: &mut World,
                    who: &str,
                    on_a: Action,
                    on_b: Action,
                    run: &mut Run| {
            let (ra, rb) = (a.act(who, on_a.clone()), b.act(who, on_b));
            let same = match (&ra, &rb) {
                (Ok(x), Ok(y)) => {
                    (x.result == y.result
                        || (matches!(on_a, Action::CreateMarket { .. })
                            && matches!((&x.result, &y.result), (Answer::Number(i), Answer::Number(j)) if *i == *j + 1)))
                        && x.transfers.len() == y.transfers.len()
                        && x.transfers
                            .iter()
                            .zip(&y.transfers)
                            .all(|(s, t)| s.amount == t.amount && s.token == t.token)
                }
                (Err(x), Err(y)) => x == y,
                _ => false,
            };
            if !same {
                let show = |r: &Result<ex_model::model::Outcome, String>| match r {
                    Ok(o) => format!("{:?}", o.result),
                    Err(t) => format!("`{t}`"),
                };
                run.fail(
                    a,
                    format!(
                        "{who} {on_a:?}: on share tokens {}, on the twin of plain tokens {}",
                        show(&ra),
                        show(&rb)
                    ),
                    Predicate::Whole,
                );
            }
            ra.is_ok()
        };
        // The same market id is one lower in the twin.
        let twin = |act: &Action| -> Action {
            let mut t = act.clone();
            match &mut t {
                Action::EnterPool { market, .. }
                | Action::ExitPool { market, .. }
                | Action::CancelAll { market }
                | Action::Take { market, .. } => *market -= 1,
                Action::PlaceLimit(o) => o.market -= 1,
                _ => {}
            }
            t
        };
        if !both(
            &mut a,
            &mut b,
            first.1,
            first.0.clone(),
            first.0.clone(),
            run,
        ) {
            run.end(a);
            continue;
        }
        for who in ["bob", "mallory"] {
            let m = a.m.markets[&2].clone();
            let act = enter(2, m.x / 2, m.y / 2, 0);
            both(&mut a, &mut b, who, act.clone(), twin(&act), run);
        }
        let second = create(
            4,
            3,
            unit * run.rng.range(1, 50),
            unit * run.rng.range(1, 50),
            fee,
        );
        let deep = both(&mut a, &mut b, "bob", second.clone(), second, run);
        let n = run.rng.range(20, 200);
        for _ in 0..n {
            if run.finding.is_some() {
                break;
            }
            let who = run.rng.pick(&people);
            let market = if deep && run.rng.chance(2) { 3 } else { 2 };
            let act = anything(run, &a, who, market);
            both(&mut a, &mut b, who, act.clone(), twin(&act), run);
            // Orders and their ids are the same in both: claims and cancels too.
            if run.rng.chance(6) {
                if let Some(id) = a.orders_of(who).first() {
                    let act = if run.rng.chance(2) {
                        Action::Claim { order: *id }
                    } else {
                        Action::Cancel { order: *id }
                    };
                    both(&mut a, &mut b, who, act.clone(), act, run);
                }
            }
        }
        // Then the bottom market moves under the others: shares are bought,
        // burnt and minted while the markets on them hold them.
        for _ in 0..run.rng.below(60) {
            let who = run.rng.pick(&people);
            let market = run.rng.range(1, if deep { 3 } else { 2 }) as u32;
            let act = anything(run, &a, who, market);
            let _ = a.act(who, act);
        }
        // Nobody can leave market 1 with shares that a market or a level holds.
        let held = a.spot("mallory", 3);
        if a.peek("mallory", &exit(1, held + 1)).is_ok() {
            run.fail(
                &a,
                "an account left market 1 with more shares than its spot row holds".into(),
                Predicate::Whole,
            );
        }
        run.steps += b.steps.len() as u64;
        run.end(a);
    }
}

/// Everything that is one market's own: its figures, levels, orders and the
/// rows of its pool, its levels and its proceeds.
fn market_state(m: &Model, market: u32) -> String {
    let mk = &m.markets[&market];
    let levels: Vec<_> = m.levels.iter().filter(|(k, _)| k.0 == market).collect();
    let orders: Vec<_> = m
        .orders
        .iter()
        .filter(|(_, o)| o.market == market)
        .collect();
    let mut rows = vec![];
    let mut own = vec![Address::pool(market), Address::paid(market)];
    own.extend(levels.iter().map(|(k, _)| Address::level(k.0, k.1, k.2)));
    for a in own {
        for token in [mk.base, mk.quote] {
            rows.push((a.to_string(), token, m.ledger.balance(&a, token)));
        }
    }
    format!("{mk:?} {levels:?} {orders:?} {rows:?}")
}

fn two_markets(run: &mut Run) {
    while !run.done() {
        // Tokens 1, 2, 3; the shared one is the quote of both markets, the
        // base of both, or the quote of one and the base of the other.
        let (first, second) = run.rng.pick(&[
            ((1u32, 2u32), (3u32, 2u32)),
            ((2, 1), (2, 3)),
            ((1, 2), (2, 3)),
        ]);
        let precision = [
            run.rng.pick(&[0u8, 4, 8]),
            run.rng.pick(&[0u8, 4, 8]),
            run.rng.pick(&[0u8, 4, 8]),
        ];
        let mut funds = vec![];
        for who in PEOPLE {
            for token in [1, 2, 3] {
                funds.push((who, token, RICH));
            }
        }
        let mut w = run.world(
            &[(1, precision[0]), (2, precision[1]), (3, precision[2])],
            &funds,
            run.rng.clone().pick(&[2u32, 32]),
        );
        let mut made = true;
        for (base, quote) in [first, second] {
            let bp = precision[base as usize - 1];
            let x = unit(bp).max(1_000_000) * run.rng.range(1, 100);
            let (num, den) = run.rng.pick(&[(1u64, 100u64), (37, 100), (1, 1), (100, 1)]);
            let y = ((x as u128 * num as u128 / den as u128) as u64).max(4096);
            made &= w
                .act(
                    "alice",
                    create(base, quote, x, y, run.rng.pick(&[0u32, 1000, 3000])),
                )
                .is_ok();
        }
        if !made {
            run.end(w);
            continue;
        }
        // Passive orders on both.
        for market in [1u32, 2] {
            let bp = w.m.markets[&market].bp;
            let at = touch(&w, market);
            for k in 0..3 {
                let (pa, pb) = (Price::at(at + 1 + k), Price::at(at - 1 - k));
                let _ = w.act(
                    "bob",
                    post(
                        market,
                        SELL,
                        least(pa, bp) * run.rng.range(1, 50),
                        ratio_of(pa),
                    ),
                );
                let _ = w.act(
                    "carol",
                    post(
                        market,
                        BUY,
                        least(pb, bp) * run.rng.range(1, 50),
                        ratio_of(pb),
                    ),
                );
            }
        }
        let start = worth(&w.m, "mallory");
        let n = run.rng.range(30, 300);
        for _ in 0..n {
            if run.finding.is_some() {
                break;
            }
            let market = run.rng.range(1, 2) as u32;
            let other = 3 - market;
            let who = run.rng.pick(&["mallory", "mallory", "mallory", "mallet"]);
            let mut a = anything(run, &w, who, market);
            // A claim or a cancel is of an order of this market.
            if let Action::Claim { order } | Action::Cancel { order } = &a {
                if w.m.orders.get(order).is_some_and(|o| o.market != market) {
                    a = Action::CancelAll { market };
                }
            }
            let before = market_state(&w.m, other);
            let _ = w.act(who, a.clone());
            if market_state(&w.m, other) != before {
                run.fail(
                    &w,
                    format!("{who} {a:?} on market {market} changed market {other}"),
                    Predicate::Whole,
                );
            }
        }
        // Both attackers are one: everything back.
        w.liquidate("mallory");
        w.liquidate("mallet");
        let mut end = worth(&w.m, "mallory");
        for (token, amount) in worth(&w.m, "mallet") {
            *end.entry(token).or_default() += amount;
        }
        let mut began = start.clone();
        for token in [1u32, 2, 3] {
            *began.entry(token).or_default() += RICH as u128;
        }
        if dominates(&end, &began) {
            run.fail(
                &w,
                format!("the attacker ends with {end:?}, having begun with {began:?}"),
                Predicate::Whole,
            );
        }
        run.note("sum worlds played on two markets", 1.0);
        run.end(w);
    }
}

fn omniscient(run: &mut Run) {
    while !run.done() {
        let (mut w, _fee) = usual(
            run,
            &[0, 300, 1000, 3000, 100_000],
            run.rng.clone().pick(&[1u32, 4, 32]),
        );
        let p0 = w.price(1);
        let start = worth(&w.m, "mallory");
        let n = run.rng.range(50, 400);
        for _ in 0..n {
            if run.rng.chance(3) {
                // Honest users trade at random.
                let who = run.rng.pick(&["bob", "carol", "victor"]);
                let a = anything(run, &w, who, 1);
                let _ = w.act(who, a);
            } else {
                // The attacker tries eight candidates on copies of the
                // state and plays the one that leaves her the most, valued
                // at the price outside (the market's first price).
                let mut best: Option<(f64, Action)> = None;
                for _ in 0..8 {
                    let a = anything(run, &w, "mallory", 1);
                    if let Ok((m, _)) = w.peek("mallory", &a) {
                        let v = value(&worth(&m, "mallory"), &px(p0));
                        if best.as_ref().is_none_or(|(b, _)| v > *b) {
                            best = Some((v, a));
                        }
                    }
                }
                if let Some((_, a)) = best {
                    let _ = w.act("mallory", a);
                }
            }
            if w.violation.is_some() {
                break;
            }
        }
        let end = change(&worth(&w.m, "mallory"), &start, &px(p0));
        run.note("max attacker's result of an episode among random honest traders (quote atoms at the first price; theirs to lose)", end);
        run.note(
            "min attacker's result of an episode among random honest traders",
            end,
        );
        run.end(w);
    }
}
