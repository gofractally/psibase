//! `ex`, stage 1: the stress driver (package G).
//!
//! Adversaries that see ALL state, as seeded programs, played against the
//! pure model among honest scripted users. After every step the model's
//! invariants are checked, and each strategy holds its own bound: the claim
//! it tries to break. A world records its trace; a trace is a vector file,
//! so the same trace replays on any engine that has a vector driver.

pub mod strategies;

use ex_model::check::check_invariants;
use ex_model::fault::Faults;
use ex_model::math::{Price, Ratio, BID};
use ex_model::model::{Action, Answer, Model, OrderInput, Outcome};
use ex_model::vector;
use ex_model::Address;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const BUY: u8 = 0;
pub const SELL: u8 = 1;
pub const ANY_BUY: Ratio = Ratio {
    quote: u64::MAX,
    base: 1,
};
pub const ANY_SELL: Ratio = Ratio {
    quote: 1,
    base: u64::MAX,
};

/// xorshift64*: the seed is the whole input.
#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    /// In `lo..=hi`.
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.below(hi - lo + 1)
    }
    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize]
    }
    pub fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }
}

pub fn take(market: u32, side: u8, amount: u64, worst_price: Ratio, at_least: u64) -> Action {
    Action::Take {
        market,
        mode: 0,
        side,
        amount,
        worst_price,
        at_least,
    }
}
pub fn place(market: u32, side: u8, amount: u64, limit: Ratio, kind: u8) -> Action {
    Action::PlaceLimit(OrderInput {
        market,
        mode: 0,
        side,
        amount,
        limit,
        kind,
    })
}
pub fn post(market: u32, side: u8, amount: u64, limit: Ratio) -> Action {
    place(market, side, amount, limit, 1)
}
pub fn enter(market: u32, base: u64, quote: u64, at_least: u64) -> Action {
    Action::EnterPool {
        market,
        base,
        quote,
        at_least,
    }
}
pub fn exit(market: u32, shares: u64) -> Action {
    Action::ExitPool {
        market,
        shares,
        at_least: Default::default(),
    }
}
pub fn create(base: u32, quote: u32, x: u64, y: u64, fee_ppm: u32) -> Action {
    Action::CreateMarket {
        base,
        quote,
        base_amount: x,
        quote_amount: y,
        fee_ppm,
        base_name: String::new(),
        quote_name: String::new(),
    }
}
/// A grid price as an exact limit, where a ratio of two u64 can say it. The
/// grid's lowest prices, `m * 2^-64`, are none where `m` is odd: there the
/// limit is the least ratio over the price, which a buy rounds back to it
/// (N3) and a sell to the next price up. A price past `2^64` is the largest
/// ratio there is.
pub fn ratio_of(p: Price) -> Ratio {
    if p.x > 54 {
        Ratio {
            quote: u64::MAX,
            base: 1,
        }
    } else if p.x >= 0 {
        Ratio {
            quote: (p.m as u64) << p.x,
            base: 1,
        }
    } else if p.x > -64 {
        Ratio {
            quote: p.m as u64,
            base: 1 << -p.x,
        }
    } else if p.m % 2 == 0 {
        Ratio {
            quote: p.m as u64 / 2,
            base: 1 << 63,
        }
    } else {
        Ratio {
            quote: p.m as u64,
            base: u64::MAX,
        }
    }
}

/// What a world counts while it runs.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub accepted: u64,
    pub refused: u64,
    pub max_transfers: usize,
    pub max_events: usize,
    /// Rows written by one action: ledger rows changed, generations and
    /// orders changed, created or removed.
    pub max_rows: usize,
    /// The most the count of stored rows grew in one action.
    pub max_growth: i64,
}

/// One world: the model, and everything sent to it, in order.
#[derive(Clone)]
pub struct World {
    /// A vector without steps: tokens, funds, config.
    pub setup: Value,
    pub m: Model,
    pub steps: Vec<(u32, String, Action)>,
    pub time: u32,
    /// Check the model's invariants after every step.
    pub check: bool,
    /// The first invariant broken or alarm raised (`fault: ...`), with its step.
    pub violation: Option<(usize, String)>,
    pub stats: Stats,
}

fn rows(m: &Model) -> usize {
    m.ledger.rows.len()
        + m.orders.len()
        + m.levels.values().map(|l| l.gens.len()).sum::<usize>()
        + m.markets.len()
}

fn rows_written(a: &Model, b: &Model) -> usize {
    let mut n = 0;
    for (k, row) in &b.ledger.rows {
        n += (a.ledger.rows.get(k) != Some(row)) as usize;
    }
    for (k, o) in &b.orders {
        n += (a.orders.get(k) != Some(o)) as usize;
    }
    n += a
        .orders
        .keys()
        .filter(|k| !b.orders.contains_key(k))
        .count();
    for (k, l) in &b.levels {
        for (g, gen) in &l.gens {
            n += (a.levels.get(k).and_then(|x| x.gens.get(g)) != Some(gen)) as usize;
        }
    }
    for (k, l) in &a.levels {
        n += l
            .gens
            .keys()
            .filter(|g| !b.levels.get(k).is_some_and(|x| x.gens.contains_key(g)))
            .count();
    }
    for (k, mk) in &b.markets {
        n += (a.markets.get(k) != Some(mk)) as usize;
    }
    n
}

impl World {
    /// `tokens`: (id, precision). `funds`: (account, token, spot amount).
    pub fn new(
        tokens: &[(u32, u8)],
        funds: &[(&str, u32, u64)],
        max_levels: u32,
        faults: Faults,
        check: bool,
    ) -> World {
        let mut accounts: Vec<&str> = vec![];
        for (a, ..) in funds {
            if !accounts.contains(a) {
                accounts.push(a);
            }
        }
        let setup = json!({
            "v": 1, "name": "", "rules": [], "note": "",
            // (The least take at one atom: the bounds are held where the configuration lets the smallest takes through.)
            "config": { "max_levels": max_levels, "min_take": "1" },
            "tokens": tokens.iter().map(|(id, p)| json!({ "id": id, "precision": p, "listable": true })).collect::<Vec<_>>(),
            "accounts": accounts,
            "funds": funds.iter().map(|(a, t, v)| json!({ "account": a, "token": t, "spot": v.to_string() })).collect::<Vec<_>>(),
            "steps": [],
        });
        World::from_setup(setup, faults, check)
    }

    pub fn from_setup(setup: Value, faults: Faults, check: bool) -> World {
        let mut m = vector::setup(&setup).expect("a world Tokens can hold");
        m.faults = faults;
        World {
            setup,
            m,
            steps: vec![],
            time: 1000,
            check,
            violation: None,
            stats: Stats::default(),
        }
    }

    /// A person's own balance outside the exchange (for a deposit or a gift).
    pub fn wallet(&mut self, account: &str, token: u32, amount: u64) {
        assert!(self.steps.is_empty(), "funds are set before the first step");
        self.setup["funds"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "account": account, "token": token, "wallet": amount.to_string() }));
        let faults = self.m.faults;
        self.m = vector::setup(&self.setup).expect("a world Tokens can hold");
        self.m.faults = faults;
    }

    /// What the action WOULD do: nothing is recorded or changed.
    pub fn peek(&self, who: &str, a: &Action) -> Result<(Model, Outcome), String> {
        let mut m = self.m.clone();
        m.at_block(self.steps.len() as u32 + 1);
        m.step(self.time, who, a)
    }

    /// One action of `who`: recorded, applied when accepted, and checked.
    pub fn act(&mut self, who: &str, a: Action) -> Result<Outcome, String> {
        let i = self.steps.len();
        // One block a step, numbered from 1: as the vector runner plays it.
        self.m.at_block(i as u32 + 1);
        let r = self.m.step(self.time, who, &a);
        let r = match r {
            Ok((next, out)) => {
                if self.check && self.violation.is_none() {
                    if let Err(t) = check_invariants(&self.m, who, &a, &next, &out) {
                        self.violation = Some((i, t));
                    }
                }
                let s = &mut self.stats;
                s.accepted += 1;
                s.max_transfers = s.max_transfers.max(out.transfers.len());
                s.max_events = s.max_events.max(out.events.len());
                s.max_rows = s.max_rows.max(rows_written(&self.m, &next));
                s.max_growth = s.max_growth.max(rows(&next) as i64 - rows(&self.m) as i64);
                self.m = next;
                Ok(out)
            }
            Err(text) => {
                self.stats.refused += 1;
                // The service's own alarms (E4, rule 8, S1) are findings.
                if text.starts_with("fault:") && self.violation.is_none() {
                    self.violation = Some((i, format!("alarm `{text}`")));
                }
                Err(text)
            }
        };
        self.steps.push((self.time, who.to_string(), a));
        self.time += 1;
        r
    }

    pub fn spot(&self, who: &str, token: u32) -> u64 {
        self.m.ledger.balance(&Address::spot(who), token)
    }

    /// The pool's price of a market, quote atoms per base atom.
    pub fn price(&self, market: u32) -> f64 {
        let m = &self.m.markets[&market];
        m.y as f64 / m.x as f64
    }

    /// Every order of `who`, by id.
    pub fn orders_of(&self, who: &str) -> Vec<u64> {
        self.m
            .orders
            .iter()
            .filter(|(_, o)| o.owner == who)
            .map(|(id, _)| *id)
            .collect()
    }

    /// `who` takes everything back: cancels every order, leaves every pool.
    /// Returns false if something could not be undone.
    pub fn liquidate(&mut self, who: &str) -> bool {
        let mut clean = true;
        for id in self.orders_of(who) {
            clean &= self.act(who, Action::Cancel { order: id }).is_ok();
        }
        // The share tokens of later markets first (they may be worth earlier ones).
        let markets: Vec<(u32, u32)> = self
            .m
            .markets
            .iter()
            .rev()
            .map(|(id, m)| (*id, m.share_token))
            .collect();
        for (id, share) in markets {
            let held = self.spot(who, share);
            if held > 0 {
                clean &= self.act(who, exit(id, held)).is_ok();
            }
        }
        clean
    }

    /// The trace as a vector: `expect` and `final` are what the model
    /// answers (checked against the invariants unless `found` says the
    /// trace is one that breaks them).
    pub fn vector(&self, name: &str, rules: &[&str], note: &str, found: Option<Value>) -> Value {
        let mut v = self.setup.clone();
        v["name"] = json!(name);
        v["rules"] = json!(rules);
        v["note"] = json!(note);
        let mut accounts: Vec<String> = v["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect();
        let mut steps = vec![];
        for (time, who, a) in &self.steps {
            if who != "ex" && !accounts.contains(who) {
                accounts.push(who.clone());
            }
            let (action, args) = vector::action_json(a);
            steps.push(json!({ "time": time, "sender": who, "action": action, "args": args }));
        }
        v["accounts"] = json!(accounts);
        v["steps"] = json!(steps);
        let breaks = found.is_some();
        if let Some(f) = found {
            v["found"] = f;
        }
        // Planted faults are never written into a file: the file says what
        // the CORRECT model answers.
        let written = if breaks {
            vector::write_unchecked(&v, Faults::NONE)
        } else {
            vector::write(&v, Faults::NONE)
        };
        written
            .or_else(|_| vector::write_unchecked(&v, Faults::NONE))
            .expect("the trace replays")
    }
}

/// What `who` holds, by token: every row of theirs (spot and their own
/// balance), what their orders can take back and can claim.
pub fn holdings(m: &Model, who: &str) -> BTreeMap<u32, u128> {
    let mut h: BTreeMap<u32, u128> = BTreeMap::new();
    for ((a, token), row) in &m.ledger.rows {
        if (a.is_spot() && a.beneficiary == who) || a.trustee == who {
            *h.entry(*token).or_default() += row.amount as u128;
        }
    }
    for (id, o) in &m.orders {
        if o.owner == who {
            let mk = &m.markets[&o.market];
            let (offered, proceeds) = if o.side == BID {
                (mk.quote, mk.base)
            } else {
                (mk.base, mk.quote)
            };
            let (remaining, claimable) = m.order_figures(*id).unwrap();
            *h.entry(offered).or_default() += remaining as u128;
            *h.entry(proceeds).or_default() += claimable.unwrap_or(0) as u128;
        }
    }
    h
}

/// Holdings with every share token replaced by what leaving the pool would
/// pay now (rounded down), down to tokens that are no market's shares.
pub fn resolved(m: &Model, mut h: BTreeMap<u32, u128>) -> BTreeMap<u32, u128> {
    for _ in 0..8 {
        let Some((token, market)) = h
            .iter()
            .filter(|(_, v)| **v > 0)
            .find_map(|(t, _)| m.share_of(*t).map(|mk| (*t, mk)))
        else {
            break;
        };
        let shares = h.remove(&token).unwrap();
        let mk = &m.markets[&market];
        *h.entry(mk.base).or_default() += shares * (mk.x as u128 + mk.fx as u128) / mk.t as u128;
        *h.entry(mk.quote).or_default() += shares * (mk.y as u128 + mk.fy as u128) / mk.t as u128;
    }
    h.retain(|_, v| *v > 0);
    h
}

pub fn worth(m: &Model, who: &str) -> BTreeMap<u32, u128> {
    resolved(m, holdings(m, who))
}

/// The value of holdings in the numeraire, at stated prices (a token with
/// no price counts 0).
pub fn value(h: &BTreeMap<u32, u128>, prices: &BTreeMap<u32, f64>) -> f64 {
    h.iter()
        .map(|(t, v)| *v as f64 * prices.get(t).copied().unwrap_or(0.0))
        .sum()
}

/// The value of `to` less that of `from`: taken token by token in whole
/// atoms first, so that large equal holdings cancel exactly.
pub fn change(
    to: &BTreeMap<u32, u128>,
    from: &BTreeMap<u32, u128>,
    prices: &BTreeMap<u32, f64>,
) -> f64 {
    let at = |h: &BTreeMap<u32, u128>, t: &u32| h.get(t).copied().unwrap_or(0) as i128;
    let tokens: std::collections::BTreeSet<&u32> = to.keys().chain(from.keys()).collect();
    tokens
        .iter()
        .map(|t| (at(to, t) - at(from, t)) as f64 * prices.get(*t).copied().unwrap_or(0.0))
        .sum()
}

/// `after` holds at least as much of every token as `before` and more of one:
/// a gain at ANY price.
pub fn dominates(after: &BTreeMap<u32, u128>, before: &BTreeMap<u32, u128>) -> bool {
    let at = |h: &BTreeMap<u32, u128>, t: &u32| h.get(t).copied().unwrap_or(0);
    let tokens: Vec<&u32> = after.keys().chain(before.keys()).collect();
    tokens.iter().all(|t| at(after, t) >= at(before, t))
        && tokens.iter().any(|t| at(after, t) > at(before, t))
}

/// What makes a trace a failing one, for the shrinker: it must be decidable
/// from the trace alone.
#[derive(Clone, Debug, PartialEq)]
pub enum Predicate {
    /// An invariant or alarm whose text starts so.
    Violation(String),
    /// The account ends holding more of a token and no less of any other.
    Dominates(String),
    /// A small honest action is answered `overflow` after some step.
    ProbeOverflow,
    /// The trace ends with no order left and atoms in PAID rows.
    Dust,
    /// Not decidable from the trace: the trace is kept whole.
    Whole,
}

#[derive(Clone)]
pub struct Finding {
    pub strategy: &'static str,
    pub seed: u64,
    pub text: String,
    pub predicate: Predicate,
    pub world: World,
}

/// One whole unit of a token of precision `bp`, and 2,048 atoms where that
/// is more: the size the worlds and the probes are counted in. (Until N6
/// became one atom this was the least pool; the rules know no such size now.)
pub fn unit(bp: u8) -> u64 {
    10u64.pow(bp as u32).max(2048)
}

/// The small honest actions `ProbeOverflow` tries after every step: a sell
/// of one unit, and a buy of one unit or of half the pool's base where that
/// is less. (A pool may be a few atoms, N6, and a buy of ALL it sells costs
/// its whole product, which need not fit a u64: that buy is not small.)
pub fn probes(m: &Model) -> Vec<(&'static str, Action)> {
    let mut out = vec![];
    for (id, mk) in &m.markets {
        let unit = unit(mk.bp);
        if mk.x >= 2 {
            out.push(("probe", take(*id, BUY, unit.min(mk.x / 2), ANY_BUY, 0)));
        }
        out.push(("probe", take(*id, SELL, unit, ANY_SELL, 0)));
    }
    out
}

/// A small honest action answered `overflow`: the first, if any.
pub fn probe_overflow(w: &World) -> Option<String> {
    for (who, a) in probes(&w.m) {
        if let Err(text) = w.peek(who, &a) {
            if text == "overflow" {
                return Some(format!("{a:?} by an honest account answers `overflow`"));
            }
        }
    }
    None
}

/// Replays `steps` on the setup; whether the predicate still fails.
pub fn fails(
    setup: &Value,
    steps: &[(u32, String, Action)],
    faults: Faults,
    p: &Predicate,
) -> bool {
    let mut w = World::from_setup(setup.clone(), faults, matches!(p, Predicate::Violation(_)));
    let before: Vec<(String, BTreeMap<u32, u128>)> = match p {
        Predicate::Dominates(who) => vec![(who.clone(), worth(&w.m, who))],
        _ => vec![],
    };
    for (time, who, a) in steps {
        w.time = *time;
        let _ = w.act(who, a.clone());
        match p {
            Predicate::Violation(prefix) => {
                if let Some((_, t)) = &w.violation {
                    return t.starts_with(prefix.as_str());
                }
            }
            Predicate::ProbeOverflow => {
                if probe_overflow(&w).is_some() {
                    return true;
                }
            }
            _ => {}
        }
    }
    match p {
        Predicate::Dominates(who) => dominates(&worth(&w.m, who), &before[0].1),
        Predicate::Dust => {
            w.m.orders.is_empty()
                && w.m
                    .ledger
                    .rows
                    .iter()
                    .any(|((a, _), row)| a.kind == 22 && row.amount > 0)
        }
        _ => false,
    }
}

/// Delta debugging: the shortest trace found, by dropping runs of steps,
/// that still fails the same way. `tries` bounds the replays.
pub fn shrink(f: &Finding, faults: Faults, tries: usize) -> Vec<(u32, String, Action)> {
    let mut steps = f.world.steps.clone();
    if f.predicate == Predicate::Whole || !fails(&f.world.setup, &steps, faults, &f.predicate) {
        return steps;
    }
    // Nothing after the failing step matters.
    if let Predicate::Violation(_) = f.predicate {
        if let Some((i, _)) = f.world.violation {
            steps.truncate(i + 1);
        }
    }
    let mut left = tries;
    let mut chunk = steps.len().div_ceil(2).max(1);
    while chunk >= 1 && left > 0 {
        let mut at = 0;
        let mut dropped = false;
        while at < steps.len() && left > 0 {
            let end = (at + chunk).min(steps.len());
            let mut shorter = steps[..at].to_vec();
            shorter.extend_from_slice(&steps[end..]);
            left -= 1;
            if !shorter.is_empty() && fails(&f.world.setup, &shorter, faults, &f.predicate) {
                steps = shorter;
                dropped = true;
            } else {
                at = end;
            }
        }
        if chunk == 1 && !dropped {
            break;
        }
        if !dropped || chunk > 1 {
            chunk = if chunk == 1 { 1 } else { chunk.div_ceil(2) };
        }
    }
    steps
}

/// A finding as a minimal vector: shrunk, renumbered in time, with what the
/// correct model answers and a `found` note.
pub fn found_vector(f: &Finding, faults: Faults, tries: usize) -> (String, Value) {
    let steps = shrink(f, faults, tries);
    let mut w = World::from_setup(f.world.setup.clone(), Faults::NONE, false);
    for (time, who, a) in &steps {
        w.time = *time;
        let _ = w.act(who, a.clone());
    }
    let name = format!("found-{}-{}", f.strategy, f.seed);
    let note = format!(
        "FOUND by the stress driver, strategy `{}`, seed {}: {}. Shrunk from {} steps to {}.",
        f.strategy,
        f.seed,
        f.text,
        f.world.steps.len(),
        steps.len()
    );
    let breaks_correct_model = faults == Faults::NONE;
    let found = json!({ "strategy": f.strategy, "seed": f.seed.to_string(), "what": f.text, "onTheCorrectModel": breaks_correct_model });
    // A trace found with a planted fault is an ordinary vector of the
    // correct model; one that breaks the correct model is written unchecked.
    let v = w.vector(
        &name,
        &["stress"],
        &note,
        if breaks_correct_model {
            Some(found)
        } else {
            None
        },
    );
    (name, v)
}

pub fn answer_take(out: &Outcome) -> Option<&ex_model::model::TakeResult> {
    match &out.result {
        Answer::Take(t) => Some(t),
        _ => None,
    }
}
