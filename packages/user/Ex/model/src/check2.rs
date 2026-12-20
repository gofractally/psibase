//! Stage 2's invariants (actions-2.md section 2), as far as the sub-stages
//! built reach: I1' and I5' (called from check.rs, where I1 and I5 stood),
//! I7, I8, I9, I10 with S2, I12, I13, I14, I15. `check::check_invariants`
//! runs them after every step.
//!
//! I8 has two halves. `walk`: every position is inside its line (M3) or its
//! side's weakest is not; it is part of `check_state`. `walk_short`: what
//! liquidating every position, weakest first, against the market as it
//! stands would leave unpaid (`Model::liquidate_all`); the drivers run it
//! after every step and REPORT the first step at which it is not nothing
//! (vectors-2.md): whether it can fail under these rules is a measurement,
//! not an invariant.

use crate::clock;
use crate::ledger::{kind, Address};
use crate::math::{mul_div_floor, MAX_LEVELS_MOST};
use crate::model::{Action, Answer, Model, Outcome};
use crate::params::{bit, PPM};
use crate::stage2::{exit_earned, Action2, Event2, QACC_BITS, QS_LIMIT};
use crate::wide::{w, W};
use crate::Faults;

fn fail<T>(text: String) -> Result<T, String> {
    Err(text)
}

/// I1': what the POOL row of a market holds beside `R + F`, per token:
/// `- SD + OWED + EXITDUE + DUE - LOST` (`DUE`: 19 Dec, what the row owes accounts on
/// their position rows).
pub fn pool_more(m: &Model, market: u32) -> [i128; 2] {
    let Some(m2) = m.s2.markets.get(&market) else {
        return [0, 0];
    };
    [0, 1].map(|t| {
        let d = &m2.debt[t];
        d.owed as i128 + d.exit_due as i128 + d.due as i128 - d.sd as i128 - d.lost as i128
    })
}

/// I5': the shares slices retired and nobody has burnt yet.
pub fn retired(m: &Model, market: u32) -> u64 {
    m.s2.markets.get(&market).map_or(0, |m2| m2.queue.retired)
}

/// Whether a row of `ex` of a kind stage 2 adds is one the model knows.
pub fn known_row(m: &Model, a: &Address, token: u32) -> bool {
    let Some(mk) = m.markets.get(&(a.tag as u32)) else {
        return false;
    };
    match a.kind {
        kind::MARGIN => token == mk.base || token == mk.quote,
        kind::QUEUE => token == mk.share_token,
        _ => false,
    }
}

/// The market a stage 2 action names.
pub fn named(action: &Action) -> Option<u32> {
    match action {
        Action::ToMargin { market, .. }
        | Action::ToSpot { market, .. }
        | Action::WithdrawMargin { market, .. } => Some(*market),
        Action::Two(a) => a.market(),
        _ => None,
    }
}

/// I8's walk, first half: every position is inside its line (M3), or its
/// side's weakest is not. "Inside" of a position that is not the weakest
/// is taken with its debt one atom less: `debt(t)` rounds up, the index is
/// kept by shares. Answers how many positions it looked at.
pub fn walk(m: &Model) -> Result<usize, String> {
    for id in m.s2.markets.keys() {
        for t in 0..2 {
            let Some((who, weak)) = m.s2.weakest(*id, t, None) else {
                continue;
            };
            if !m.inside_position(*id, weak) {
                continue;
            }
            for ((a, mk), p) in &m.s2.positions {
                if mk == id && p.ds[t] > 0 && !m.inside_but_an_atom(*id, p) {
                    return fail(format!("I8: {a} owes token {t} of market {id} and is not inside its line, while the weakest of that side ({who}) is"));
                }
            }
        }
    }
    Ok(m.s2.positions.len())
}

/// I8's walk, second half: the first market and token whose positions, all
/// covered whole against the market as it stands, would book a loss or
/// leave a debt the market cannot cover, beyond an atom a position.
pub fn walk_short(m: &Model) -> Option<crate::debt::Short> {
    if m.s2.positions.values().all(|p| p.ds == [0, 0]) {
        return None;
    }
    m.liquidate_all()
        .into_iter()
        .find(|s| s.loss + s.stuck > s.positions as u64)
}

/// NO DEFAULT (run 5; r4 section 10 and S2, actions-2.md I16): every position
/// can be covered in full at this state. For a position owing `D > 0` of `t`
/// with collateral `C`: `FF0 = PPM + fee_ppm + penalty_ppm` (the cover's fee
/// and penalty, NO maintenance margin); it reaches a level of `W(t)` at `P`
/// when `C * P * PPM >= D * FF0` (a bid; an ask the other way round); `B` the
/// counted sizes of the levels it reaches; `z = RR[t] + B - SD[t]` with the
/// reserves at the AVERAGE; it holds when `z >= floor[t]` (19 Dec, ruling C (alpha): the
/// floor of the pool's reserve; before: `z > 0`) and
/// `C * z^2 * PPM >= D * KR * FF0`: `z^2 / KR` is the pool's price after
/// EVERY debt of `t` was covered into the levels and the pool at the
/// average, the worst price any cover is made at. It is M3 with the margin
/// read as 1. M1 is taken first: the margin rows as they stand.
pub fn no_default(m: &Model) -> Result<(), String> {
    no_default_at(m, false)
}

/// I16's test, and with `as_it_stands` the SAME test with the pool's reserves AS THEY STAND in
/// place of the average. A cover sells into the pool as it stands, and the tie keeps the
/// band's width between the two harmless only for a position INSIDE ITS LINE; one that an
/// action left outside its line can pass I16 at the average and be short at the pool already
/// (run 5, 19 Dec, the long run's seed 155: a `payBack` under its sender's break-even). Since
/// rule 15's "a repayment never weakens" it is ASSERTED BESIDE I16 wherever I16 is
/// (`held_as_written`, the worlds and the streams): it names the step that leaves a position
/// short, not the poke after it. No rule of its own promises it; a state that fails it is a
/// finding.
/// (19 Dec, ruling C (alpha): I16, at the average, asks `z` at or over the reserve's floor.
/// At the pool as it stands the floor is asked by its own line, `sells_what_is_lent`; this
/// test then reads THE PRICE ALONE: tokens there, is the collateral enough at the pool's
/// price.)
pub fn no_default_at(m: &Model, as_it_stands: bool) -> Result<(), String> {
    each_owing(m, as_it_stands, &mut |o: Owing| {
        if o.short() == 0 {
            return Ok(());
        }
        let Owing {
            who,
            id,
            t,
            c,
            d,
            z,
            rr,
            ..
        } = o;
        fail(format!(
            "I16, no default: {who} owes {d} of token {t} of market {id} with collateral {c}; with every debt of that token covered at {} the pool is left {z} of {rr} and that does not repay it",
            if as_it_stands {
                "the pool as it stands"
            } else {
                "the average"
            },
        ))
    })
}

/// One position's figures under I16's test: it owes `d` of token `t` (after M1) with
/// collateral `c`; `z` what the pool is left of `t` with every debt of `t` covered.
struct Owing<'a> {
    who: &'a str,
    id: u32,
    t: usize,
    c: u64,
    d: u64,
    z: u128,
    kr: W,
    ff0: u64,
    rr: u64,
    /// The floor of the pool's reserve of `t` (19 Dec, ruling C (alpha)): I16 asks `z` at
    /// or over it.
    floor: u64,
    /// `B`: the counted sizes of the levels of W it reaches.
    b: u128,
    /// What the pool lacks of `t` to cover every debt of it and stay at its floor:
    /// `SD[t] + floor[t] - RR[t] - B`, 0 when the tokens are there.
    lack: u128,
    /// The reserves are the pool's as it stands (else: at the average).
    stands: bool,
}

impl Owing<'_> {
    /// The atoms of its debt that I16's test says its collateral does not repay:
    /// `d - floor(c * z^2 * PPM / (KR * FF0))`, 0 when the test holds (all of `d` at `z = 0`).
    fn short(&self) -> u64 {
        let (c, d, z) = (w(self.c), w(self.d), w(self.z));
        let cost = self.kr.mul(w(self.ff0));
        if self.z == 0 || (!self.stands && self.z < self.floor as u128) {
            // With every debt of the token covered the pool would stand under its floor
            // (I16, at the average). At the pool AS IT STANDS the floor is asked by its own
            // line, `sells_what_is_lent`, and this test reads the price alone.
            return self.d;
        }
        if c.mul(z).mul(z).mul(w(PPM)) >= d.mul(cost) {
            return 0;
        }
        let pays = c.mul(z).mul(z).mul(w(PPM)).div_floor(cost).to_u64();
        self.d - pays.map_or(0, |p| p.min(self.d))
    }
}

/// THE POOL CAN SELL WHAT IS LENT (19 Dec, the coordinator's ruling on the stream's finding,
/// shape (a), point 3), the line after every action: for every token `t` that is owed and
/// every position that owes it, AT THE POOL AS IT STANDS, `R[t] - floor[t] + B >= SD[t]`
/// (`B` the counted sizes of the levels of W the position reaches, as I16 counts them; no
/// lend levels: `R[t] - floor[t] >= SD[t]`), OR a cover of `t` is due (the weakest position
/// of `t` is not inside its line, M3) and can be made in this state: the pool above its
/// floor and the levels that position reaches hold ALL IT OWES. (Under reading (alpha) a
/// cover beside a pool that lacks the tokens has the whole debt for its target: a cover
/// lowers the reserve and what is lent together and brings nobody inside while `z` is under
/// the floor. "The pool is over its floor" would not do: the stream's seed 2 with C4b's
/// tokens test planted off passes such a step and meets the dry cover in the next.)
/// It is the half of I16 at the pool as it stands that asks for the TOKENS, by its own
/// name: the price is not read.
/// WHAT IT ALLOWS, AS I8 DOES (a finding of 19 Dec, not a rule): a COVER STEP does not lower
/// the reserve and what is lent by the same amount. The step's repayment of `r` lowers `SD`
/// by M2's `drop <= r` (the rest, under three atoms, goes to the fee pot), and what the step
/// raised over the debt (K4's excess) is paid to the position. So where the line fails after
/// an action it must not fail by more than it did before it, but by 2 atoms and the excess
/// for each cover step of the token the action made. Nothing else is allowed: not interest
/// (C4b asks the tokens at the pool as it stands), not a trade, a slice or a borrow.
pub fn sells_what_is_lent(before: &Model, after: &Model, out: &Outcome) -> Result<(), String> {
    let mut was = std::collections::BTreeMap::new();
    let _ = each_owing(before, true, &mut |o: Owing| {
        let worst = was.entry((o.id, o.t)).or_insert(0u128);
        *worst = (*worst).max(o.lack);
        Ok(())
    });
    each_owing(after, true, &mut |o: Owing| {
        if o.lack == 0 {
            return Ok(());
        }
        let due = after.s2.weakest(o.id, o.t, None).is_some_and(|(_, p)| {
            !after.inside_position(o.id, p)
                && o.rr.saturating_sub(o.floor) as u128 + o.b
                    >= after.debt(o.id, o.t, p.ds[o.t]) as u128
        });
        if due {
            return Ok(());
        }
        let covers: u128 = out
            .more
            .covers
            .iter()
            .filter(|c| c.market == o.id && c.t == o.t)
            .map(|c| c.raised.saturating_sub(c.debt) as u128 + 2)
            .sum();
        let most = was.get(&(o.id, o.t)).copied().unwrap_or(0) + covers;
        if o.lack <= most {
            return Ok(());
        }
        fail(format!(
            "the pool can sell what is lent: market {} token {}: the pool holds {} with a floor of {}, {} owes of it and reaches levels of {}, and to cover every debt of the token the pool lacks {} above its floor (allowed: {most}, what it lacked before and its cover steps' rounding), and {}",
            o.id,
            o.t,
            o.rr,
            o.floor,
            o.who,
            o.b,
            o.lack,
            "no cover of it is due that the pool could make in full"
        ))
    })
}

/// I16's measure, for the reports (no rule of its own): THE LARGEST SHORTFALL at this state,
/// at the average: over every position that owes, the atoms of its debt that I16's test says
/// its collateral does not repay. `(account, market, token place, atoms)`; None: nobody is
/// short (I16 holds).
pub fn largest_shortfall(m: &Model) -> Option<(String, u32, usize, u64)> {
    let mut worst: Option<(String, u32, usize, u64)> = None;
    let _ = each_owing(m, false, &mut |o: Owing| {
        let short = o.short();
        if short > worst.as_ref().map_or(0, |x| x.3) {
            worst = Some((o.who.to_string(), o.id, o.t, short));
        }
        Ok(())
    });
    worst
}

/// THE LEAVERS' WAITS (run 5, R1; a measure for the reports, no rule of its own). A person
/// WAITS from the action after which shares of theirs wait in a market's exit queue (rule
/// 18) to the action after which none do: the slices retired them all, an entry netted
/// them, or the request was taken back. `after` is given the state after every accepted
/// action; the times are block times, in seconds. A wait is seen to end at the first action
/// after the slice that ended it (no action, no clock step).
#[derive(Clone, Debug, Default)]
pub struct Leavers {
    since: std::collections::BTreeMap<(String, u32), u32>,
    /// The waits that ended, and the longest of them.
    pub ended: u32,
    pub worst: u32,
    /// The seconds of all the waits that ended, together (for their mean).
    pub total: u64,
}

impl Leavers {
    pub fn after(&mut self, m: &Model, now: u32) {
        let waiting = |key: &(String, u32)| {
            m.s2.exit_figures(&key.0, key.1)
                .is_some_and(|(shares, _)| shares > 0)
        };
        let (mut ended, mut worst, mut total) = (0, self.worst, 0u64);
        self.since.retain(|key, since| {
            if waiting(key) {
                return true;
            }
            ended += 1;
            worst = worst.max(now.saturating_sub(*since));
            total += now.saturating_sub(*since) as u64;
            false
        });
        self.ended += ended;
        self.worst = worst;
        self.total += total;
        for key in m.s2.exits.keys() {
            if waiting(key) {
                self.since.entry(key.clone()).or_insert(now);
            }
        }
    }

    /// Those still waiting at `now`: how many, and the longest wait so far among them.
    pub fn still(&self, now: u32) -> (u32, u32) {
        let longest = self.since.values().map(|s| now.saturating_sub(*s)).max();
        (self.since.len() as u32, longest.unwrap_or(0))
    }
}

/// I16's walk: every position that owes (after M1), with the figures of its test.
fn each_owing(
    m: &Model,
    as_it_stands: bool,
    f: &mut dyn FnMut(Owing) -> Result<(), String>,
) -> Result<(), String> {
    for (id, m2) in &m.s2.markets {
        let Some(mk) = m.markets.get(id) else {
            continue;
        };
        let rr = if as_it_stands {
            [mk.x, mk.y]
        } else {
            m.s2.reference_reserves(*id, mk.x, mk.y)
        };
        let kr = w(rr[0]).mul(w(rr[1]));
        let ff0 = PPM + mk.fee_ppm as u64 + m2.params.penalty_ppm as u64;
        let tokens = [mk.base, mk.quote];
        for t in 0..2 {
            let sd = m2.debt[t].sd;
            if sd == 0 {
                continue;
            }
            // The committed levels of the lender side of `t`, best first, the
            // first `edge_walk_max` of them, each at its WHOLE committed size, the
            // orders under notice too, until they have LEFT (run 5, C of 21:50:
            // no thinning; an order leaves only after the covers its leaving
            // causes). Read from the orders.
            let side = if t == 1 {
                crate::math::BID
            } else {
                crate::math::ASK
            };
            let mut levels: Vec<(crate::model::LevelKey, u32, u64)> =
                m.s2.lend
                    .range(((*id, side, 0), 0)..=((*id, side, u32::MAX), u32::MAX))
                    .filter(|(_, lg)| lg.sl > 0)
                    .filter_map(|((key, g), _)| {
                        let gen = m
                            .levels
                            .get(key)?
                            .gens
                            .get(g)
                            .filter(|gen| gen.open && gen.s > 0)?;
                        let whole: u128 =
                            m.s2.lend_orders
                                .values()
                                .filter(|lo| lo.key == *key && lo.g == *g)
                                .map(|lo| lo.sl)
                                .sum();
                        let size = w(whole).mul(w(gen.r)).div_floor(w(gen.s)).to_u64()?;
                        Some((*key, *g, size))
                    })
                    .collect();
            if side == crate::math::BID {
                levels.reverse();
            }
            levels.truncate(m2.params.edge_walk_max as usize);
            for ((who, market), p) in &m.s2.positions {
                if market != id || p.ds[t] == 0 {
                    continue;
                }
                let row = Address::margin(who, *id);
                let c = m.ledger.balance(&row, tokens[1 - t]);
                let d = m
                    .debt(*id, t, p.ds[t])
                    .saturating_sub(m.ledger.balance(&row, tokens[t]));
                if d == 0 {
                    continue;
                }
                let b: u128 = levels
                    .iter()
                    .filter(|(key, _, _)| {
                        let price = crate::math::Price::from_rank(key.2).scaled();
                        if t == 1 {
                            w(c).mul(price).mul(w(PPM)) >= w(d).mul(w(ff0)).shl(64)
                        } else {
                            w(c).mul(w(PPM)).shl(64) >= w(d).mul(price).mul(w(ff0))
                        }
                    })
                    .map(|(_, _, size)| *size as u128)
                    .sum();
                let have = rr[t] as u128 + b;
                let z = have.saturating_sub(sd as u128);
                f(Owing {
                    who,
                    id: *id,
                    t,
                    c,
                    d,
                    z,
                    kr,
                    ff0,
                    rr: rr[t],
                    floor: crate::debt::floor_of(mk.bp, t),
                    b,
                    lack: (sd as u128 + crate::debt::floor_of(mk.bp, t) as u128)
                        .saturating_sub(have),
                    stands: as_it_stands,
                })?;
            }
        }
    }
    Ok(())
}

/// NEVER WEAKER BY ONE'S OWN ACTION (run 5, the coordinator's word on rule 15, 19 Dec;
/// actions-2.md rule 15 and I17). For each position of the SENDER that owes a token `t`
/// after the step, with `C`, `C'` its margin row's balance of the other token before and
/// after, `D'` what it owes after, and `D` what the shares it had BEFORE are worth at the
/// share price AFTER (`debt_of(ds before, SD after, DS after)`: interest and other people's
/// covers move the share price inside the same action and are not the sender's doing), the
/// position is WEAKER when `C' * D < C * D'`. Then:
/// - after a `payBack`: never (rule 15: a repayment never weakens the position);
/// - after any other action: only if a margin test passed after it: the position is inside
///   its line (M3: `toSpot`, `withdrawMargin`, a margin take that took no new debt), or it
///   took new debt and meets the creation test (M4: a margin take that borrowed).
/// A position a cover step of this action covered is left out (K3 to K6 are the rules' own
/// doing, with their own checks).
pub fn never_weaker(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    let paying = matches!(action, Action::Two(Action2::PayBack { .. }));
    for ((who, id), p) in &after.s2.positions {
        if who != sender || p.ds == [0, 0] {
            continue;
        }
        if out
            .more
            .covers
            .iter()
            .any(|c| c.account == *who && c.market == *id)
        {
            continue;
        }
        let (Some(mk), Some(m2)) = (after.markets.get(id), after.s2.markets.get(id)) else {
            continue;
        };
        let was = before.s2.positions.get(&(who.clone(), *id));
        let row = Address::margin(who, *id);
        let tokens = [mk.base, mk.quote];
        for t in 0..2 {
            if p.ds[t] == 0 {
                continue;
            }
            let debt = &m2.debt[t];
            let had = was.map_or(0, |b| b.ds[t]);
            let d = crate::debt::debt_of(had, debt.sd, debt.ds);
            let d1 = crate::debt::debt_of(p.ds[t], debt.sd, debt.ds);
            let c = before.ledger.balance(&row, tokens[1 - t]);
            let c1 = after.ledger.balance(&row, tokens[1 - t]);
            if w(c1).mul(w(d)) >= w(c).mul(w(d1)) {
                continue;
            }
            let figures = format!(
                "{who} in market {id}, token {t}: collateral {c} -> {c1}, debt {d} -> {d1} (at the share price after)"
            );
            if paying {
                return fail(format!(
                    "rule 15: a repayment left its sender weaker: {figures}"
                ));
            }
            let borrowed = p.ds[t] > had && after.creation(*id, t, p, None).is_ok();
            if !borrowed && !after.inside_position(*id, p) {
                return fail(format!(
                    "I17: {action:?} left its sender weaker with no margin test passed after it: {figures}"
                ));
            }
        }
    }
    Ok(())
}

/// I18 (run 5, the coordinator's 21:50 decision, C): A LEND ORDER'S LEAVING LEAVES NOBODY
/// OUTSIDE. Where an action took a lendable order of an OPEN generation out of the count
/// (its owner's `cancel` or `cancelAll`, anybody's `endNotice`: the order is gone or its
/// `sl` is 0) and COVER is open: the weakest position owing the token the order offered is
/// inside its line when the action ends. (An order whose generation CLOSED was bought
/// whole and keeps its `sl` until it is claimed: K2's and K1b's matter, not a leaving.)
pub fn leaving_leaves_inside(before: &Model, after: &Model) -> Result<(), String> {
    if !after.s2.is_open(bit::COVER) {
        return Ok(());
    }
    for (id, lo) in before.s2.lend_orders.iter().filter(|(_, lo)| lo.sl > 0) {
        if after.s2.lend_orders.get(id).is_some_and(|is| is.sl > 0) {
            continue;
        }
        let open = before
            .levels
            .get(&lo.key)
            .and_then(|l| l.gens.get(&lo.g))
            .is_some_and(|gen| gen.open);
        if !open {
            continue;
        }
        let t = crate::lend::lent_token(lo.key.1);
        if let Some((who, p)) = after.s2.weakest(lo.key.0, t, None) {
            if !after.inside_position(lo.key.0, p) {
                return fail(format!(
                    "I18: lend order {id} left the count of market {} and {who}, owing token {t}, is outside its line",
                    lo.key.0
                ));
            }
        }
    }
    Ok(())
}

/// Whether every market's parameters, and the defaults, keep the tie that
/// "no default" needs (`MarginParams::holds`). Since run 5's 21:00 decision
/// rule 21 refuses parameters that do not (the band off; a band of 5%
/// beside a cushion of 5.5% and a debt limit of a half; thirty days of
/// interest in one clock step), so only a state made BY HAND is not tied
/// (a vector's `config.byHand`): in such a state I16 is promised by nobody.
pub fn tied(m: &Model) -> bool {
    m.s2.defaults.holds() && m.s2.markets.values().all(|m2| m2.params.holds())
}

/// I16 for a driver that runs the rules AS WRITTEN (the vectors): after a
/// step of a run whose parameters kept the tie throughout, every position
/// can be covered in full, at the average and at the pool as it stands, and
/// K6 booked nothing.
pub fn held_as_written(after: &Model, out: &Outcome) -> Result<(), String> {
    if let Some((mk, t, loss, _)) = out.more.losses.first() {
        return fail(format!(
            "I16, no default: K6 booked a loss of {loss} of token {t} of market {mk}"
        ));
    }
    no_default(after)?;
    // And at the pool as it stands (run 5, the coordinator's word on rule 15, thing 3).
    no_default_at(after, true)
}

/// C4's bound, the test, as the checker reads it (run 5, the coordinator's 22:30 decision,
/// B): the position `p` owing `t`, once `extra` more interest of `t` is charged, can be
/// covered in full: I16's inequality (`FF0`, no margin) with `SD[t] + extra`, its debt at
/// that `SD`, its collateral as counted, the reserves at the average and W's counted sizes.
/// The 19 Dec 01:20 decision, shape (a), with the exact margin (R1): `FF0` is raised here by
/// `ceil(FF0 / (min_position - 1))` ppm, the rounding of the positions beside the weakest:
/// such a position's debt is rounded up by an atom of its own, under `1 / (min_position - 1)`
/// of what it owes (I16's own test, `no_default`, is NOT raised: it stays exact for every
/// position).
fn can_pay(at: &Model, id: u32, t: usize, p: &crate::stage2::Position, extra: u64) -> bool {
    let (mk, m2) = (&at.markets[&id], &at.s2.markets[&id]);
    let Some(sd) = m2.debt[t].sd.checked_add(extra) else {
        return false;
    };
    let d = crate::debt::debt_of(p.ds[t], sd, m2.debt[t].ds);
    if d == 0 {
        return true;
    }
    let c = p.held[1 - t];
    let rr = at.s2.reference_reserves(id, mk.x, mk.y);
    let kr = w(rr[0]).mul(w(rr[1]));
    let exact = PPM + mk.fee_ppm as u64 + m2.params.penalty_ppm as u64;
    let ff0 = exact + exact.div_ceil((m2.params.min_position as u64).max(2) - 1);
    let b: u128 = at
        .walk_w(id, t)
        .into_iter()
        .filter(|(key, _, _)| {
            let price = crate::math::Price::from_rank(key.2).scaled();
            if t == 1 {
                w(c).mul(price).mul(w(PPM)) >= w(d).mul(w(ff0)).shl(64)
            } else {
                w(c).mul(w(PPM)).shl(64) >= w(d).mul(price).mul(w(ff0))
            }
        })
        .map(|(_, _, size)| size as u128)
        .sum();
    let z = (rr[t] as u128 + b).saturating_sub(sd as u128);
    // (19 Dec, ruling C (alpha): `z` at or over the reserve's floor. And the coordinator's
    // ruling on the stream's finding, point 3: the tokens are there at the pool AS IT STANDS,
    // `R[t] + B >= SD[t] + extra + floor[t]`.)
    let floor = crate::debt::floor_of(mk.bp, t) as u128;
    z > 0
        && z >= floor
        && [mk.x, mk.y][t] as u128 + b >= sd as u128 + floor
        && w(c).mul(w(z)).mul(w(z)).mul(w(PPM)) >= w(d).mul(kr).mul(w(ff0))
}

/// The interest a clock step at `time` charges of token `t`, from C4's figure `as_written`
/// (run 5, the 22:30 decision, B): no more than leaves `weakest(t)`, as the state before
/// has it, able to be covered in full, with the average as C2 of this step leaves it and
/// the clock at `time`. Worked apart from the engine: the largest `j <= as_written` with
/// `can_pay(j)`, found from below.
fn charged(before: &Model, id: u32, t: usize, time: u32, as_written: u64) -> u64 {
    let Some(b) = before.s2.markets.get(&id) else {
        return as_written;
    };
    if as_written == 0 || time <= b.time {
        return as_written;
    }
    let Some((_, p)) = before.s2.weakest(id, t, None) else {
        return as_written;
    };
    let p = p.clone();
    let mut at = before.clone();
    at.faults = crate::fault::Faults::NONE;
    let pool = &before.markets[&id];
    let m2 = at.s2.markets.get_mut(&id).expect("market");
    m2.slow = clock::slow_after(b.slow, pool.x, pool.y, b.params.slow_window, time - b.time);
    m2.time = time;
    if can_pay(&at, id, t, &p, as_written) {
        return as_written;
    }
    if !can_pay(&at, id, t, &p, 0) {
        return 0;
    }
    // `can_pay` falls once and stays down as `j` grows: the last `j` that can.
    let (mut can, mut cannot) = (0u64, as_written);
    while cannot - can > 1 {
        let mid = can + (cannot - can) / 2;
        if can_pay(&at, id, t, &p, mid) {
            can = mid;
        } else {
            cannot = mid;
        }
    }
    can
}

/// C4 of the clock step of an action that left the market's clock at `time`, worked from
/// the state before: the interest as the rate gives it, then the bound.
fn clock_interest(before: &Model, after: &Model, id: u32, t: usize, time: u32) -> u64 {
    let b = &before.s2.markets[&id];
    if time <= b.time {
        return 0;
    }
    let was = &b.debt[t];
    let started = after.s2.is_open(bit::BORROW) && was.stepped < after.s2.borrow_since;
    let rate = if started {
        b.params.rate_initial_ppm
    } else {
        was.rate
    };
    let i = crate::debt::interest(was.sd, rate, time - b.time, b.params.accrue_max, was.icarry).0;
    charged(before, id, t, time, i)
}

/// What must hold of any state.
pub fn check_state(m: &Model) -> Result<(), String> {
    let (l, s) = (&m.ledger, &m.s2);
    if s.open & !s.built != 0 {
        return fail(format!(
            "rule 20: open {} holds a part that is not built ({})",
            s.open, s.built
        ));
    }
    let has = |part: u32| s.open & part == part;
    if (has(bit::BORROW) && !has(bit::BAND | bit::COVER | bit::QUEUE))
        || (has(bit::LEND) && !has(bit::BORROW))
        || (s.open & (bit::SUPPORT | bit::CLOSE | bit::REST) != 0 && !has(bit::COVER))
    {
        return fail(format!(
            "rule 20: open {} lacks a part another part needs",
            s.open
        ));
    }
    if !s.defaults.valid(MAX_LEVELS_MOST, Faults::NONE) {
        return fail("rule 21: the defaults are not valid params".into());
    }
    if s.markets.len() != m.markets.len() {
        return fail("a market without its stage 2 figures".into());
    }
    for (id, mk) in &m.markets {
        let m2 = s
            .markets
            .get(id)
            .ok_or(format!("market {id}: no stage 2 figures"))?;
        if !m2.params.valid(MAX_LEVELS_MOST, Faults::NONE) {
            return fail(format!(
                "rule 21: market {id}: params that `bad params` refuses"
            ));
        }
        // I7, I8, and I11 as far as this build goes (no lender is paid).
        for (t, d) in m2.debt.iter().enumerate() {
            let shares: u128 = s
                .positions
                .iter()
                .filter(|((_, market), _)| market == id)
                .map(|(_, p)| p.ds[t])
                .sum();
            if shares != d.ds {
                return fail(format!(
                    "I7: market {id} token {t}: DS is {}, the positions hold {shares} debt shares",
                    d.ds
                ));
            }
            if (d.ds > 0) != (d.sd > 0) {
                return fail(format!(
                    "I7: market {id} token {t}: SD {} with DS {}",
                    d.sd, d.ds
                ));
            }
            // I11, written apart from the engine: LIN from the levels and the edge.
            let side = if t == 1 {
                crate::math::BID
            } else {
                crate::math::ASK
            };
            let mut lin = 0u128;
            let mut unclaimed = 0u128;
            for ((key, g), lg) in s
                .lend
                .range(((*id, side, 0), 0)..=((*id, side, u32::MAX), u32::MAX))
            {
                let gen = m.levels.get(key).and_then(|l| l.gens.get(g));
                let open = gen.is_some_and(|gen| gen.open);
                let mine: Vec<&crate::stage2::LendOrder> = s
                    .lend_orders
                    .values()
                    .filter(|lo| lo.key == *key && lo.g == *g)
                    .collect();
                if mine.is_empty() {
                    return fail(format!("I11: market {id} level {key:?} generation {g}: lend figures kept with no order of kind LEND in it"));
                }
                // Run 5 (C of 21:50, no thinning): `SL` is the shares of the level's
                // lendable orders and `SN` those of them under notice, both from the
                // orders; `size` is the EARNING size, of the shares that gave no notice.
                let (mut size, mut free) = (0u128, 0u128);
                if open {
                    let sl: u128 = mine.iter().map(|lo| lo.sl).sum();
                    let sn: u128 = mine
                        .iter()
                        .filter(|lo| lo.notice_ends != 0)
                        .map(|lo| lo.sl)
                        .sum();
                    if (sl, sn) != (lg.sl, lg.sn) {
                        return fail(format!("I11: market {id} level {key:?} generation {g}: SL {} SN {}, its orders say {sl}, {sn}", lg.sl, lg.sn));
                    }
                    let gen = gen.expect("open");
                    if lg.sl > gen.s {
                        return fail(format!("I11: market {id} level {key:?} generation {g}: SL {} over the generation's shares {}", lg.sl, gen.s));
                    }
                    free = sl - sn;
                    if free > 0 {
                        size = w(free)
                            .mul(w(gen.r))
                            .div_floor(w(gen.s))
                            .to_u128()
                            .unwrap_or(u128::MAX);
                    }
                } else if (lg.sl, lg.sn) != (0, 0) {
                    return fail(format!("I11: market {id} level {key:?} generation {g}: closed, and still in the lend index (SL {})", lg.sl));
                }
                let earns = d.earn_edge != 0
                    && if t == 1 {
                        key.2 >= d.earn_edge
                    } else {
                        key.2 <= d.earn_edge
                    };
                if earns {
                    lin += size;
                }
                // What its orders may claim once it is settled at `A` as it stands.
                let mut gacc = lg.gacc;
                if earns && free > 0 && d.a > lg.snap_a {
                    gacc += w(d.a - lg.snap_a)
                        .mul(w(size))
                        .div_floor(w(free))
                        .to_u128()
                        .unwrap_or(0);
                }
                if lg.snap_a > d.a {
                    return fail(format!("I11: market {id} level {key:?} generation {g}: its snapshot {} is ahead of A {}", lg.snap_a, d.a));
                }
                for lo in mine {
                    if lo.gacc0 > gacc {
                        return fail(format!("I11: market {id}: an order's gacc0 {} is ahead of its generation's {gacc}", lo.gacc0));
                    }
                    // (Run 5, shape (c): under a notice it has what `giveNotice` fixed.)
                    let accrued = if lo.notice_ends == 0 {
                        w(lo.sl)
                            .mul(w(gacc - lo.gacc0))
                            .shr(64)
                            .to_u128()
                            .unwrap_or(u128::MAX)
                    } else {
                        0
                    };
                    let earned = lo.ifix as u128 + accrued;
                    if earned < lo.itaken as u128 {
                        return fail(format!("I11: market {id}: an order has taken {} of interest and earned {earned}", lo.itaken));
                    }
                    unclaimed += earned - lo.itaken as u128;
                }
            }
            if lin != d.lin as u128 {
                return fail(format!(
                    "I11: market {id} token {t}: LIN is {}, the earning levels hold {lin}",
                    d.lin
                ));
            }
            if unclaimed > d.owed as u128 {
                return fail(format!("I11: market {id} token {t}: the lend orders may claim {unclaimed} of interest, OWED is {}", d.owed));
            }
            // I19 (19 Dec, THE DUE FIGURE): `DUE[t]` is the sum of what the market's
            // positions are due from the pool, to the atom.
            let due: u128 = s
                .positions
                .iter()
                .filter(|((_, market), _)| market == id)
                .map(|(_, p)| p.due[t] as u128)
                .sum();
            if due != d.due as u128 {
                return fail(format!(
                    "I19: market {id} token {t}: DUE is {}, the positions are due {due}",
                    d.due
                ));
            }
            // (I8's first sentence, `R[t] >= SD[t]`, is checked by the step: `check_step`.)
        }
        // I5', the queue's row.
        let q = &m2.queue;
        let waiting = q.waiting();
        let row = l.balance(&Address::queue(*id), mk.share_token);
        if row as u128 != waiting + q.retired as u128 {
            return fail(format!(
                "I5': market {id}: QUEUE row {row}, waiting {waiting} + retired {}",
                q.retired
            ));
        }
        // The queue's own consistency, and I12.
        let mut due = [0u128; 2];
        let mut rows = 0;
        for (g, gen) in &q.gens {
            if gen.open != (gen.qr > 0) || *g > q.qg {
                return fail(format!(
                    "market {id} queue generation {g}: open = {}, QR = {}, newest {}",
                    gen.open, gen.qr, q.qg
                ));
            }
            let mine: Vec<&crate::stage2::Exit> = s
                .exits
                .iter()
                .filter(|((_, market), e)| market == id && e.g == *g)
                .map(|(_, e)| e)
                .collect();
            if mine.len() != gen.n as usize || mine.is_empty() {
                return fail(format!("market {id} queue generation {g}: {} rows, counted {} (a generation without rows is swept)", mine.len(), gen.n));
            }
            let stake: u128 = mine.iter().map(|e| e.stake).sum();
            if stake != gen.qs {
                return fail(format!("rule 18: market {id} queue generation {g}: its rows hold {stake} stake units, `QS` is {}", gen.qs));
            }
            // Rule 18's bound: what a slice cannot state in `qacc` stays under 2^-48 of an atom.
            if gen.qs >= QS_LIMIT {
                return fail(format!("rule 18: market {id} queue generation {g}: {} stake units; a generation takes joiners only under 2^112", gen.qs));
            }
            rows += gen.n;
            for t in 0..2 {
                due[t] += gen.due[t] as u128;
                // I12, to the last 2^-160 of an atom: what the slices put
                // aside for the generation is what its rows may claim and its
                // remainder; nothing else, and nothing of it is anywhere else.
                if gen.acc[t].bits() > 256 {
                    return fail(format!(
                        "market {id} queue generation {g}: `qacc` outgrew 256 bits"
                    ));
                }
                let (mut theirs, mut taken) = (gen.rem[t], W::ZERO);
                for e in &mine {
                    let Some((had, _)) = exit_earned(e.stake, gen.acc[t], e.acc0[t]) else {
                        return fail(format!(
                            "market {id} queue generation {g}: an exit's earnings do not fit"
                        ));
                    };
                    if had < e.taken[t] {
                        return fail(format!("market {id}: an exit took more than it earned"));
                    }
                    theirs = theirs
                        .add(w(e.stake).mul(gen.acc[t].sub(e.acc0[t])))
                        .add(w(e.owed[t]).shl(QACC_BITS));
                    taken = taken.add(w(e.taken[t]).shl(QACC_BITS));
                }
                if theirs != taken.add(w(gen.due[t]).shl(QACC_BITS)) {
                    return fail(format!("I12: market {id} queue generation {g} token {t}: {} was put aside and not claimed; its rows and its remainder hold another sum", gen.due[t]));
                }
            }
        }
        if rows != q.rows {
            return fail(format!(
                "market {id}: {rows} exit rows in its generations, counted {}",
                q.rows
            ));
        }
        for t in 0..2 {
            if due[t] != m2.debt[t].exit_due as u128 {
                return fail(format!(
                    "I12: market {id} token {t}: EXITDUE {}, the generations hold {}",
                    m2.debt[t].exit_due, due[t]
                ));
            }
        }
        if q.rows == 0 && q.retired != 0 {
            return fail(format!(
                "market {id}: {} retired shares and no exit row to burn them",
                q.retired
            ));
        }
    }
    // D14, rule 22: a MARGIN row stands on 0x25 (anyone may deposit, only
    // `ex` moves it out), the queue's row on 0x21.
    for ((a, token), row) in &l.rows {
        let want = match a.kind {
            kind::MARGIN => crate::ledger::terms::MARGIN,
            kind::QUEUE => crate::ledger::terms::QUEUE,
            _ => continue,
        };
        if a.trustee == crate::EX && row.terms != want {
            return fail(format!(
                "rule 22: the row {a} of token {token} stands on terms {:#x}, not {want:#x}",
                row.terms
            ));
        }
    }
    for ((account, market), e) in &s.exits {
        if !s
            .markets
            .get(market)
            .is_some_and(|m2| m2.queue.gens.contains_key(&e.g))
        {
            return fail(format!(
                "the exit of {account} in market {market} is in no generation"
            ));
        }
    }
    for ((account, market), p) in &s.positions {
        let mk = m.markets.get(market).ok_or("a position of no market")?;
        if *p == Default::default() {
            return fail(format!(
                "the position of {account} in market {market} is empty and kept"
            ));
        }
        // I9.
        for (t, token) in [mk.base, mk.quote].into_iter().enumerate() {
            let row = l.balance(&Address::margin(account, *market), token);
            if row < p.held[t] {
                return fail(format!("I9: {account} market {market} token {token}: the margin row holds {row}, counted {}", p.held[t]));
            }
        }
        // I7 (M2), I15.
        if p.ds[0] > 0 && p.ds[1] > 0 {
            return fail(format!("I7: {account} owes both tokens of market {market}"));
        }
        for t in 0..2 {
            if p.ds[t] > 0 && p.held[t] > 0 {
                return fail(format!(
                    "I7 (M2): {account} holds {} of token {t} of market {market} and owes it",
                    p.held[t]
                ));
            }
        }
        let lends = s
            .lend_orders
            .values()
            .filter(|lo| lo.owner == *account && lo.key.0 == *market && lo.sl > 0)
            .count();
        if lends != p.lend_orders as usize {
            return fail(format!(
                "I15: {account} has {lends} lend orders in market {market}, counted {}",
                p.lend_orders
            ));
        }
        if p.ds != [0, 0] && p.lend_orders > 0 {
            return fail(format!(
                "I15: {account} both owes and lends in market {market}"
            ));
        }
    }
    for (id, lo) in &s.lend_orders {
        if !m
            .orders
            .get(id)
            .is_some_and(|o| o.kind == 2 && o.owner == lo.owner)
        {
            return fail(format!(
                "the lend figures of order {id} have no order of kind LEND"
            ));
        }
    }
    walk(m).map(|_| ())
}

/// I13: the most transfers an action of stage 2 may send (section 6).
fn most_transfers(before: &Model, action: &Action) -> Option<usize> {
    let l = before.max_levels as usize;
    // K1: `k * (Lc + 4)`, and a look's repayment (M2) for each of the two positions a round looks at.
    let k1 = |market: u32| {
        before
            .s2
            .markets
            .get(&market)
            .filter(|_| before.s2.is_open(bit::COVER))
            .map_or(0, |m2| {
                m2.params.covers_per_action as usize * (m2.params.cover_levels_max as usize + 6) + 2
            })
    };
    // K1c (run 5, the coordinator's 22:30 decision, A): the clock step of ANY action that
    // names a market may be followed by K1. A margin `take` and `payBack` have K1's
    // transfers in their row already and share the one count `covers_per_action` with the
    // clock's: their rows stand. Every other action's row is what the action sends ITSELF,
    // and the clock's K1 is counted apart (`clock_k1_bound`), so one transfer too many in a
    // row is still seen.
    let kc = 0;
    Some(match action {
        // With debt: `toMargin` is the move and ONE repayment, of what M1
        // counted and what the move brought together (run 4 (vi)); a move
        // out is a counted deposit's repayment and the move (section 6).
        Action::ToMargin { .. } => 2 + kc,
        // E of 22:30: a move out makes K1's cover steps first (the count it shares with
        // the clock's); they are counted apart (`More::out`), and its own row stands.
        Action::ToSpot { .. } | Action::WithdrawMargin { .. } => 2 + kc,
        Action::Take { market, mode, .. } if *mode != 0 => l + 5 + k1(*market),
        Action::ExitPool { .. } if before.s2.is_open(bit::QUEUE) => 1 + kc,
        // Rule 4c: the two amounts into the pool and the shares out. Its K1's cover steps
        // are counted apart (`More::out`), as before a taking out.
        Action::EnterInProportion { .. } => 3 + kc,
        // 7L: stage 1's transfers and the interest. Run 5 (the coordinator's
        // (xi)): up to 4 (what remains, the proceeds, the dust of the
        // proceeds when the order is the last of its generation, the
        // interest). SEEN in run 5 (the vector `bounds-lend-order`): 5, in
        // one corner the decision did not count: the LAST order of a CLOSED
        // generation that kept something of what it offered (a bid left
        // unable to buy one atom). Stage 1's sweep then sends two transfers,
        // the dust of what was offered and the dust of the proceeds, and
        // what remains is not 0. The checker holds 4, and 5 there only.
        Action::Cancel { order } | Action::Claim { order }
            if before.s2.lend_orders.contains_key(order) =>
        {
            let kept = before.orders.get(order).is_some_and(|o| {
                before
                    .levels
                    .get(&(o.market, o.side, o.price.rank()))
                    .and_then(|l| l.gens.get(&o.g))
                    .is_some_and(|g| !g.open && g.n == 1 && g.final_r > 0)
            });
            // E of 22:30: `cancel` of a lend order makes K1's cover steps first; they are
            // counted apart (`More::out`), and the 4 (5) stand.
            4 + kept as usize + kc
        }
        Action::Two(a) => match a {
            Action2::OpenMargin { .. }
            | Action2::Poke { .. }
            | Action2::SetOpen { .. }
            | Action2::GiveNotice { .. }
            | Action2::EndNotice { .. }
            | Action2::SetParams { .. } => kc,
            Action2::Credit { .. } => 2 + kc,
            Action2::ClaimExit { .. } => 3 + kc,
            // Rule 24: one payment a token.
            Action2::ClaimDue { .. } => 2 + kc,
            Action2::CancelExit { .. } => 4 + kc,
            // Section 6, with a look's repayment (M2) beside each step; and K1c's before it.
            Action2::Cover { market, max } => before.s2.markets.get(market).map_or(0, |m2| {
                *max as usize * (m2.params.cover_levels_max as usize + 6) + kc
            }),
            Action2::PayBack { market, .. } => l + 3 + 1 + k1(*market),
        },
        _ => return None,
    })
}

/// What must hold of one accepted step. `named`: the market the action names.
pub fn check_step(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
    named: Option<u32>,
) -> Result<(), String> {
    let own = matches!(
        action,
        Action::TokensTransfer { .. } | Action::TokensSetReject { .. }
    );
    let margin_mode = matches!(action, Action::Take { mode, .. } if *mode != 0);
    // 19 Dec (the coordinator): A FIGURE THAT DOES NOT FIT IS A FAILED STEP, like a default
    // under I16, wherever a step check runs (the streams, the vectors' runner). The engine
    // goes on (C4: the token's interest of that clock step is not charged; K4: the excess
    // stays in the reserve); no play at a real supply reaches either, and a stream that did
    // would stop here and say so.
    if let Some((mk, t, amount)) = out.more.unfit.first() {
        return fail(format!(
            "C4: market {mk} token {t}: {amount} of interest was not charged: a figure it feeds would not fit"
        ));
    }
    if let Some((who, mk, t, amount)) = out.more.kept.first() {
        return fail(format!(
            "K4: {who} market {mk} token {t}: an excess of {amount} did not fit what the pool owes and stayed in the reserve"
        ));
    }
    // 19 Dec (ruling B's alarm): a cover that is due and cannot be made because the pool can
    // sell none of the token is a fault of construction, never a quiet wait.
    if let Some((who, mk, t)) = out.more.dry.first() {
        return fail(format!(
            "K4: {who} market {mk} token {t}: a cover was due and nothing could be sold: the pool can sell none of the token"
        ));
    }
    let moves = matches!(action, Action::ToMargin { .. } | Action::ToSpot { .. });
    let sets_open = matches!(action, Action::Two(Action2::SetOpen { .. }));
    let sets_params = matches!(action, Action::Two(Action2::SetParams { .. }));
    // Rule 15 and I17 (run 5): no action leaves its sender's position weaker untested.
    never_weaker(before, sender, action, after, out)?;
    // I19's step (19 Dec): what an account is due from the pool moves only by its rules.
    due_moves(before, sender, action, after, out, named)?;
    // I18 (run 5, C of 21:50): a lend order's leaving leaves nobody outside.
    leaving_leaves_inside(before, after)?;
    // H of 22:30, THE SERVICE'S RULE (a state made by hand, `config.noBooking`): NOTHING IS
    // BOOKED. A position K1 cannot cover in full is left outside; no cover step reaches K6.
    if after.s2.no_booking {
        if let Some((mk, t, loss, _)) = out.more.losses.first() {
            return fail(format!(
                "H: under the service's rule nothing is booked, and K6 booked a loss of {loss} of token {t} of market {mk}"
            ));
        }
    }
    // S2, I10: by the transfers.
    // A position K1 or rule 14 looked at: its rows are counted and may repay (M2); one that was covered pays its cover.
    let looked = |a: &Address| {
        a.is_margin()
            && out
                .more
                .looked
                .iter()
                .any(|(who, mk)| *who == a.beneficiary && *mk as u64 == a.tag)
    };
    let covered = |a: &Address| {
        a.is_margin()
            && out
                .more
                .covers
                .iter()
                .any(|c| c.account == a.beneficiary && c.market as u64 == a.tag)
    };
    for t in &out.transfers {
        // A cover's reward: MARGIN of the covered position -> SPOT of the sender (K5).
        let reward = t.data.w == "reward" && covered(&t.from) && t.to == Address::spot(sender);
        if t.data.w == "reward" && !reward {
            return fail(format!(
                "I10: a reward {} -> {} that is not a covered position's to the sender",
                t.from, t.to
            ));
        }
        if t.from.is_margin() && t.from.beneficiary != sender {
            let m2_of_looked = t.data.w == "repay" && looked(&t.from) && t.to.kind == kind::POOL;
            let of_cover = matches!(t.data.w, "cover" | "reward") && covered(&t.from);
            if !m2_of_looked && !of_cover {
                return fail(format!(
                    "S2: {} was debited in an action of {sender}",
                    t.from
                ));
            }
            continue;
        }
        if t.to.is_margin()
            && t.to.beneficiary != sender
            && !(t.data.w == "cover" && covered(&t.to) && t.from.kind == kind::POOL)
        {
            return fail(format!(
                "I10: {} was paid {} in an action of {sender}",
                t.to, t.data.w
            ));
        }
        let margin = t.from.is_margin() || t.to.is_margin();
        let spot = t.from.is_spot() || t.to.is_spot();
        if reward || looked(&t.from) || looked(&t.to) {
            continue;
        }
        if margin_mode && spot {
            return fail(format!(
                "I10: a take in margin mode named the spot row {} -> {}",
                t.from, t.to
            ));
        }
        if margin && spot && !moves {
            return fail(format!(
                "I10: {} -> {}: only rule 12 moves between SPOT and MARGIN",
                t.from, t.to
            ));
        }
        if margin
            && !margin_mode
            && !matches!(
                action,
                Action::ToMargin { .. }
                    | Action::ToSpot { .. }
                    | Action::WithdrawMargin { .. }
                    | Action::Two(_)
            )
        {
            return fail(format!(
                "I10: {action:?} is no action of the margin account and named {} -> {}",
                t.from, t.to
            ));
        }
    }
    // S2, by the rows: a margin row falls only inside an action of `ex` sent
    // by its beneficiary that names its market; a queue row changes only in
    // an action that names its market.
    let keys: std::collections::BTreeSet<_> = before
        .ledger
        .rows
        .keys()
        .chain(after.ledger.rows.keys())
        .collect();
    for (a, token) in keys {
        let (was, is) = (
            before.ledger.balance(a, *token),
            after.ledger.balance(a, *token),
        );
        if was == is {
            continue;
        }
        if a.is_margin() && !(looked(a) && Some(a.tag as u32) == named) {
            if is < was && (own || a.beneficiary != sender) {
                return fail(format!(
                    "S2: {a} token {token} fell in {action:?} of {sender}"
                ));
            }
            if !own && (a.beneficiary != sender || Some(a.tag as u32) != named) {
                return fail(format!(
                    "I10: {a} token {token} changed in {action:?} of {sender}"
                ));
            }
        }
        if a.trustee == crate::EX && a.kind == kind::QUEUE && Some(a.tag as u32) != named {
            return fail(format!(
                "the queue row {a} changed in an action that named market {named:?}"
            ));
        }
    }
    // Nothing is done for another's position or exit, nor for a market the action does not name.
    for (key, p) in before.s2.positions.iter().chain(after.s2.positions.iter()) {
        let seen = Some(key.1) == named && out.more.looked.contains(key);
        // 16b: anybody ends a notice that has ended; the owner's count of lendable orders falls by one, and nothing else of the position moves.
        let ended = match action {
            Action::Two(Action2::EndNotice { order }) => {
                let (was, is) = (
                    before.s2.positions.get(key).cloned().unwrap_or_default(),
                    after.s2.positions.get(key).cloned().unwrap_or_default(),
                );
                before
                    .s2
                    .lend_orders
                    .get(order)
                    .is_some_and(|lo| lo.owner == key.0 && lo.key.0 == key.1)
                    && (was.held, was.ds) == (is.held, is.ds)
                    && was.lend_orders == is.lend_orders + 1
            }
            _ => false,
        };
        if (key.0 != sender || Some(key.1) != named)
            && !seen
            && !ended
            && before.s2.positions.get(key) != after.s2.positions.get(key)
        {
            return fail(format!(
                "I13: the position of {} in market {} changed in {action:?} of {sender} ({p:?})",
                key.0, key.1
            ));
        }
    }
    for (key, e) in before.s2.exits.iter().chain(after.s2.exits.iter()) {
        if (key.0 != sender || Some(key.1) != named)
            && before.s2.exits.get(key) != after.s2.exits.get(key)
        {
            return fail(format!(
                "I13: the exit of {} in market {} changed in {action:?} of {sender} ({e:?})",
                key.0, key.1
            ));
        }
    }
    for (id, m2) in &after.s2.markets {
        let Some(b) = before.s2.markets.get(id) else {
            continue;
        };
        if b != m2 && Some(*id) != named {
            return fail(format!(
                "I13: the stage 2 figures of market {id} changed in an action that named {named:?}"
            ));
        }
        if m2.time < b.time {
            return fail(format!("C1: the clock of market {id} went back"));
        }
        // Event 15: one for each loss in the order booked; `toLost` is what the loss added
        // to LOST. (Run 5, the coordinator's (xv): the event no longer carries the total;
        // what the events of an action told must add up to what LOST rose by.)
        for t in 0..2 {
            let token = [after.markets[id].base, after.markets[id].quote][t];
            let told: Vec<(u64, u64)> = out
                .more
                .events
                .iter()
                .filter_map(|e| match e {
                    Event2::LossBooked {
                        market,
                        token: of,
                        amount,
                        to_lost,
                    } if market == id && *of == token => Some((*amount, *to_lost)),
                    _ => None,
                })
                .collect();
            let booked: Vec<(u64, u64)> = out
                .more
                .losses
                .iter()
                .filter(|l| l.0 == *id && l.1 == t)
                .map(|l| (l.2, l.3))
                .collect();
            let lost = b.debt[t].lost + told.iter().map(|x| x.1).sum::<u64>();
            if told != booked || lost != m2.debt[t].lost {
                return fail(format!("event 15: market {id} token {t}: told {told:?}, booked {booked:?}; LOST was {} and is {}", b.debt[t].lost, m2.debt[t].lost));
            }
        }
        // C2, worked again from the state before: the average is fed the
        // price the earlier block left, for the whole gap, with the old window.
        let pool = &before.markets[id];
        let want = if m2.time > b.time {
            clock::slow_after(
                b.slow,
                pool.x,
                pool.y,
                b.params.slow_window,
                m2.time - b.time,
            )
        } else {
            b.slow
        };
        // K4: a cover step carries the average by what it moved the pool.
        let want = want
            + out
                .more
                .covers
                .iter()
                .filter(|c| c.market == *id)
                .map(|c| c.slow_moved)
                .sum::<i64>();
        if m2.slow != want {
            return fail(format!("C2: market {id}: the average is {} after a gap of {} s; the pool as the earlier block left it gives {want}", m2.slow, m2.time - b.time));
        }
        // K1'S TURN (run 5, the coordinator's decision on K1's order, 19 Dec), from the
        // cover steps the action reports, apart from the engine. (1) THE FIGURE: after a
        // step that covered, the turn is the token it did not cover; with no step it
        // stays. (2) THE CHOICE, where the action has no legs of its own (`poke`,
        // `cover`): a step that covered the token whose turn it was NOT says nobody
        // owing the turn's token was outside then; a cover of the other token moves the
        // price and the average in that token's favour and takes nothing its debtors
        // count, so, unless a later step of the action covered it, its weakest position
        // is inside when the action ends. (Not in a state made by hand where the service
        // leaves a position outside, H of 22:30.)
        let mut turn = b.cover_turn as usize;
        let steps: Vec<usize> = out
            .more
            .covers
            .iter()
            .filter(|c| c.market == *id)
            .map(|c| c.t)
            .collect();
        let mut passed = vec![];
        for (i, t) in steps.iter().enumerate() {
            if *t != turn && !steps[i + 1..].contains(&turn) && !passed.contains(&turn) {
                passed.push(turn);
            }
            turn = 1 - *t;
        }
        if m2.cover_turn as usize != turn {
            return fail(format!(
                "K1's turn: market {id}: the turn was {} and the action's cover steps covered {steps:?}; it is {} and should be {turn}",
                b.cover_turn, m2.cover_turn
            ));
        }
        let no_legs = matches!(
            action,
            Action::Two(Action2::Poke { .. }) | Action::Two(Action2::Cover { .. })
        );
        if no_legs && !after.s2.no_booking {
            for u in passed {
                let Some((who, p)) = after.s2.weakest(*id, u, None) else {
                    continue;
                };
                let (c, d) = (p.held[1 - u], after.debt(*id, u, p.ds[u]));
                let line = after.line(*id, u);
                let (_, depth) = after.reached(&line, *id, c, d);
                if p.ds[u] > 0 && !line.inside(c, d, depth) {
                    return fail(format!(
                        "K1's turn: market {id}: it was token {u}'s turn, a step covered the other token ({steps:?}), and {who}, owing token {u}, is outside its line"
                    ));
                }
            }
        }
        // C3 and its gate: the rate and `stepped` move only in a clock step
        // that advanced, only while BORROW is open, and `stepped` never
        // passes the clock nor goes back.
        for t in 0..2 {
            let (was, is) = (&b.debt[t], &m2.debt[t]);
            if (was.rate, was.stepped) != (is.rate, is.stepped)
                && !(m2.time > b.time && after.s2.is_open(bit::BORROW))
            {
                return fail(format!("C3: market {id} token {t}: the rate went from {} (stepped {}) to {} (stepped {}) with BORROW closed, or without a clock step", was.rate, was.stepped, is.rate, is.stepped));
            }
            if is.stepped < was.stepped || is.stepped > m2.time {
                return fail(format!(
                    "C3: market {id} token {t}: `stepped` went from {} to {} at {}",
                    was.stepped, is.stepped, m2.time
                ));
            }
            if is.stepped != was.stepped && is.stepped < after.s2.borrow_since {
                return fail(format!("C3: market {id} token {t}: the rate stepped from a time before BORROW opened ({})", after.s2.borrow_since));
            }
        }
        // I7: `SD` changes only by C4 (up), a borrow (up), a repayment (down, by at most what was repaid) and K6.
        let tokens = [pool.base, pool.quote];
        for t in 0..2 {
            let (was, is) = (&b.debt[t], &m2.debt[t]);
            let started = after.s2.is_open(bit::BORROW) && was.stepped < after.s2.borrow_since;
            let rate = if started {
                b.params.rate_initial_ppm
            } else {
                was.rate
            };
            let interest = if m2.time > b.time {
                crate::debt::interest(
                    was.sd,
                    rate,
                    m2.time - b.time,
                    b.params.accrue_max,
                    was.icarry,
                )
                .0
            } else {
                0
            };
            let interest = charged(before, *id, t, m2.time, interest);
            let sum = |w: &str, from_pool: bool| {
                out.transfers
                    .iter()
                    .filter(|x| {
                        x.token == tokens[t]
                            && x.data.w == w
                            && x.data.mk == *id
                            && (x.from.kind == kind::POOL) == from_pool
                            && (x.from.is_margin() || x.to.is_margin())
                    })
                    .map(|x| x.amount as u128)
                    .sum::<u128>()
            };
            let borrowed = sum("borrow", true);
            let covered: u128 = out
                .more
                .covers
                .iter()
                .filter(|c| c.market == *id && c.t == t)
                .map(|c| c.raised.min(c.debt) as u128 + c.loss as u128)
                .sum();
            let paid_back = match (action, out.more.take) {
                (Action::Two(Action2::PayBack { market, .. }), Some(take))
                    if market == id
                        && after
                            .s2
                            .positions
                            .get(&(sender.to_string(), *id))
                            .map_or(0, |p| p.ds[1 - t])
                            == 0
                        && before
                            .s2
                            .positions
                            .get(&(sender.to_string(), *id))
                            .is_some_and(|p| p.ds[t] > 0) =>
                {
                    take.repaid as u128
                }
                _ => 0,
            };
            let most = was.sd as u128 + interest as u128 + borrowed;
            let least = most.saturating_sub(sum("repay", false) + covered + paid_back);
            if (is.sd as u128) > most || (is.sd as u128) < least {
                return fail(format!("I7: market {id} token {t}: SD went from {} to {}; interest {interest}, borrowed {borrowed}, repaid at most {}", was.sd, is.sd, most - least));
            }
        }
        if m2.params != b.params && !sets_params {
            return fail(format!(
                "rule 21: the parameters of market {id} changed in {action:?}"
            ));
        }
    }
    // Rules 20, 21: only `ex`, only by these two actions; MARGIN, BAND,
    // COVER and QUEUE are never cleared.
    if (sets_open || sets_params) && sender != crate::EX {
        return fail(format!(
            "rule {}: {action:?} was accepted from {sender}",
            if sets_open { 20 } else { 21 }
        ));
    }
    if (after.s2.open, after.s2.built) != (before.s2.open, before.s2.built) && !sets_open {
        return fail(format!("rule 20: the open parts changed in {action:?}"));
    }
    if after.s2.borrow_since != before.s2.borrow_since
        && !(sets_open && after.s2.is_open(bit::BORROW) && !before.s2.is_open(bit::BORROW))
    {
        return fail(format!(
            "rule 20: the time BORROW opened changed in {action:?}"
        ));
    }
    if after.s2.defaults != before.s2.defaults && !sets_params {
        return fail(format!("rule 21: the defaults changed in {action:?}"));
    }
    if before.s2.open & bit::KEPT & !after.s2.open != 0 {
        return fail(format!(
            "rule 20: open went from {} to {}: a part that is never cleared was cleared",
            before.s2.open, after.s2.open
        ));
    }
    // Rule 18: pro rata by stake. Nobody's waiting shares rise (beyond an
    // atom of rounding) but by their own request.
    for (key, e) in &before.s2.exits {
        let own_request =
            key.0 == sender && Some(key.1) == named && matches!(action, Action::ExitPool { .. });
        let (Some((was, _)), Some((is, _))) = (
            before.s2.exit_figures(&key.0, key.1),
            after.s2.exit_figures(&key.0, key.1),
        ) else {
            continue;
        };
        if !own_request && after.s2.exits.get(key).is_some_and(|a| a.g == e.g) && is > was + 1 {
            return fail(format!("rule 18: the waiting shares of {} in market {} rose from {was} to {is} in {action:?} of {sender}", key.0, key.1));
        }
    }
    // I9: equal after an action of the person that reads the position.
    let reads = margin_mode
        || matches!(
            action,
            Action::ToMargin { .. }
                | Action::ToSpot { .. }
                | Action::WithdrawMargin { .. }
                | Action::Two(Action2::Credit { .. })
                | Action::Two(Action2::PayBack { .. })
        );
    // ... and after a cover step, or a look, of a position.
    for (who, id) in &out.more.looked {
        let Some(mk) = after.markets.get(id) else {
            continue;
        };
        let held = after
            .s2
            .positions
            .get(&(who.clone(), *id))
            .map_or([0, 0], |p| p.held);
        for (t, token) in [mk.base, mk.quote].into_iter().enumerate() {
            let row = after.ledger.balance(&Address::margin(who, *id), token);
            if row != held[t] {
                return fail(format!("I9: after a cover looked at {who} in market {id} its margin row holds {row} of token {token}, counted {}", held[t]));
            }
        }
    }
    if let (true, Some(id)) = (reads, named) {
        let Some(mk) = after.markets.get(&id) else {
            return fail(format!(
                "I9: {action:?} of {sender} was accepted for market {id}, which does not exist"
            ));
        };
        let held = after
            .s2
            .positions
            .get(&(sender.to_string(), id))
            .map_or([0, 0], |p| p.held);
        for (t, token) in [mk.base, mk.quote].into_iter().enumerate() {
            let row = after.ledger.balance(&Address::margin(sender, id), token);
            if row != held[t] {
                return fail(format!("I9: after {action:?} the margin row of {sender} holds {row} of token {token}, counted {}", held[t]));
            }
        }
    }
    // I12: what slices retire in a step is bounded by the rate over the time since the last.
    if let Some(id) = named {
        if let (Some(b), Some(a), Some(b2), Some(a2)) = (
            before.markets.get(&id),
            after.markets.get(&id),
            before.s2.markets.get(&id),
            after.s2.markets.get(&id),
        ) {
            let minted = match (&out.result, action) {
                (Answer::Enter(r), Action::EnterPool { .. } | Action::EnterInProportion { .. }) => {
                    r.shares
                }
                _ => 0,
            };
            let left = b.t as u128 + minted as u128 - a.t as u128;
            let stage1_exit =
                matches!(action, Action::ExitPool { .. }) && !before.s2.is_open(bit::QUEUE);
            let waiting = b2.queue.waiting().min(u64::MAX as u128) as u64;
            let most = if waiting == 0 {
                0
            } else {
                let p = b2.params;
                let gap = if a2.time > b2.time {
                    (a2.time - b2.queue.paid_at).min(p.exit_gap_cap)
                } else {
                    0
                };
                let by_rate = p.exit_rate_ppm as u128 * b.t as u128 * gap as u128
                    / (p.exit_day as u128 * PPM as u128);
                (by_rate + (gap > 0) as u128 + minted.min(waiting) as u128).min(waiting as u128)
            };
            // (Not asked under the leaver's-wait trial, a model-only switch: there a request
            // leaves whole at its notice's end.)
            let trial = before.s2.leaver != crate::stage2::LeaverTrial::Off;
            if !stage1_exit && left > most && !trial {
                return fail(format!("I12: market {id}: {left} shares left the pool by slices in one step; the rate allows {most}"));
            }
            // 18s, worked again: what a slice does not pay as a whole share
            // is carried (unless it paid all that waited, or `exit_day` changed).
            if a2.time > b2.time
                && waiting > 0
                && a2.queue.qg == b2.queue.qg
                && a2.params.exit_day == b2.params.exit_day
            {
                let p = b2.params;
                let gap = (a2.time - b2.queue.paid_at).min(p.exit_gap_cap);
                let num =
                    p.exit_rate_ppm as u128 * b.t as u128 * gap as u128 + b2.queue.qcarry as u128;
                let den = p.exit_day as u128 * PPM as u128;
                let want = if num / den > waiting as u128 {
                    0
                } else {
                    num % den
                };
                if a2.queue.qcarry as u128 != want {
                    return fail(format!(
                        "18s: market {id}: the queue carries {} of {den}; the slice leaves {want}",
                        a2.queue.qcarry
                    ));
                }
            }
        }
    }
    queue_step(before, sender, action, after, out)?;
    // I13: the transfers of an action.
    if let Some(most) = most_transfers(before, action) {
        // The clock's K1 (K1c): at most `Lc + 6` transfers a cover step it made, and the two
        // looks' repayments.
        // Run 5 (19 Dec), counted to the transfer so that one too many is seen: the clock's
        // transfers are the action's first; of them the looks' repayments (MARGIN -> POOL,
        // `repay`) are at most 2; a cover step sends at most `Lc` from levels, one to PAID,
        // one to the pool's row, what was raised over the debt back, and its reward, the
        // last two only where there is one.
        let (sent, steps) = out.more.clock;
        let lc = named
            .and_then(|id| before.s2.markets.get(&id))
            .map_or(0, |m2| m2.params.cover_levels_max as usize);
        let looks = out
            .transfers
            .iter()
            .take(sent)
            .filter(|t| t.data.w == "repay" && t.from.is_margin())
            .count();
        let of_steps: usize = out
            .more
            .covers
            .iter()
            .take(steps)
            .map(|c| lc + 2 + (c.raised > c.debt) as usize + (c.reward > 0) as usize)
            .sum();
        if looks > 2 || sent - looks > of_steps {
            return fail(format!(
                "I13: the clock's K1 sent {sent} transfers ({looks} of them looks' repayments) in {steps} cover steps; at most {of_steps} and 2"
            ));
        }
        // E of 22:30: K1 before something is taken out, counted the same way: its transfers
        // follow the clock's.
        let (sent2, steps2) = out.more.out;
        let looks2 = out
            .transfers
            .iter()
            .skip(sent)
            .take(sent2)
            .filter(|t| t.data.w == "repay" && t.from.is_margin())
            .count();
        let of_steps2: usize = out
            .more
            .covers
            .iter()
            .skip(steps)
            .take(steps2)
            .map(|c| lc + 2 + (c.raised > c.debt) as usize + (c.reward > 0) as usize)
            .sum();
        if looks2 > 2 || sent2 - looks2 > of_steps2 {
            return fail(format!(
                "I13: K1 before a taking out sent {sent2} transfers ({looks2} of them looks' repayments) in {steps2} cover steps; at most {of_steps2} and 2"
            ));
        }
        let shared = matches!(action, Action::Take { mode, .. } if *mode != 0)
            || matches!(action, Action::Two(Action2::PayBack { .. }));
        let own = if shared {
            out.transfers.len()
        } else {
            out.transfers.len() - sent - sent2
        };
        if own > most {
            return fail(format!(
                "I13: {action:?} sent {} transfers ({}); at most {most}",
                own,
                out.transfers
                    .iter()
                    .map(|t| format!("{} {}", t.data.w, t.amount))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    // I14: no pool leg ends beyond the band on the side it moved to.
    for leg in &out.more.pool_legs {
        if leg.cover {
            // A cover's legs are not bounded by 9b (K4).
            continue;
        }
        let Some(m2) = after.s2.markets.get(&leg.market) else {
            continue;
        };
        let ((x0, y0), (x1, y1)) = (leg.before, leg.after);
        if (leg.buy && x1 < m2.debt[0].sd) || (!leg.buy && y1 < m2.debt[1].sd) {
            return fail(format!(
                "I8: a pool leg of market {} paid out what is lent",
                leg.market
            ));
        }
        let speed = m2.params.speed_ppm as u64;
        if !after.s2.is_open(bit::BAND) || speed == 0 {
            continue;
        }
        let [rb, rq] = clock::ref_reserves(x0, y0, m2.slow);
        let (price, reference) = (w(y1).mul(w(rb)).mul(w(PPM)), w(x1).mul(w(rq)));
        let beyond = if leg.buy {
            price > reference.mul(w(PPM + speed))
        } else {
            price < reference.mul(w(PPM - speed.min(PPM)))
        };
        if beyond {
            return fail(format!("I14: a pool leg of market {} ended at ({x1}, {y1}), beyond the band of {speed} ppm around the reference reserves ({rb}, {rq})", leg.market));
        }
    }
    // I8's first sentence AS IT HOLDS (run 4), after the legs' own check above.
    for (id, m2) in &after.s2.markets {
        let Some(b) = before.s2.markets.get(id) else {
            continue;
        };
        // "`R[t] >= SD[t]` after every action" does not hold as written: a sale (9b) or a
        // slice of the exit queue (18b) may take the reserve down to exactly what is lent, and
        // the next clock step's interest (C4) then puts SD above R. What holds: no action
        // leaves the reserve further under what is lent than it was, but by (1) the interest
        // its own clock step charged (worked again from the state before, with a poke) and
        // (2) for each of its cover steps, what the step raised over the debt (K4's excess,
        // paid to the position) and the rounding of its repayment (M2's `r - drop`, under
        // three atoms, to the pot): a cover's pool leg pays the token out of the reserve and
        // the repayment takes the same off what is lent, but for those.
        for t in 0..2 {
            let reserve = |m: &Model| [m.markets[id].x, m.markets[id].y][t];
            let (r, sd) = (reserve(after), m2.debt[t].sd);
            if r >= sd {
                continue;
            }
            let interest = clock_interest(before, after, *id, t, m2.time);
            let covers: u64 = out
                .more
                .covers
                .iter()
                .filter(|c| c.market == *id && c.t == t)
                .map(|c| c.raised.saturating_sub(c.debt) + 2)
                .sum();
            let most = b.debt[t].sd.saturating_sub(reserve(before)) + interest + covers;
            if sd - r > most {
                return fail(format!(
                    "I8: market {id} token {t}: the reserve {r} is under what is lent, {sd}, by more than it was with the clock step's interest and the covers' rounding ({most})"
                ));
            }
        }
    }
    // 19 Dec (the coordinator's ruling, shape (a), point 3): THE POOL CAN SELL WHAT IS LENT,
    // after every action of a run whose parameters keep the tie (a state made by hand is
    // promised nothing, as under I16). Read last: I8 above names a reserve UNDER what is
    // lent first.
    if tied(after) {
        sells_what_is_lent(before, after, out)?;
    }
    Ok(())
}

/// I19's step (19 Dec, THE DUE FIGURE), by the transfers and the cover steps alone:
/// - a figure FALLS only in its owner's `claimDue` of that market, TO NOTHING (whole or
///   wait), and the owner is paid exactly the fall, POOL -> SPOT (`"due"`); no other
///   transfer says `"due"`;
/// - a figure RISES only by (1) what the account's cover steps of this action raised over
///   the debt and no transfer POOL -> MARGIN paid (the excess is paid whole or owed
///   whole: a step is one or the other), and (2) for the SENDER of a `cancel`, `cancelAll`
///   or `claim` that took a lend order of its own off the book, that order's interest.
fn due_moves(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
    named: Option<u32>,
) -> Result<(), String> {
    let claims = match action {
        Action::Two(Action2::ClaimDue { market }) => Some(*market),
        _ => None,
    };
    let mut paid = [0u64; 2];
    for t in &out.transfers {
        if t.data.w != "due" {
            continue;
        }
        let (Some(market), Some(m)) = (claims, claims.and_then(|mk| before.markets.get(&mk)))
        else {
            return fail(format!("I19: a payment `due` in {action:?}"));
        };
        if t.from != Address::pool(market) || t.to != Address::spot(sender) {
            return fail(format!("I19: a payment `due` {} -> {}", t.from, t.to));
        }
        match [m.base, m.quote].iter().position(|token| *token == t.token) {
            Some(place) => paid[place] += t.amount,
            None => return fail(format!("I19: a payment `due` of token {}", t.token)),
        }
    }
    let leaves = matches!(
        action,
        Action::Cancel { .. } | Action::CancelAll { .. } | Action::Claim { .. }
    ) && before.s2.lend_orders.iter().any(|(id, lo)| {
        lo.owner == sender && Some(lo.key.0) == named && !after.orders.contains_key(id)
    });
    let keys: std::collections::BTreeSet<&(String, u32)> = before
        .s2
        .positions
        .keys()
        .chain(after.s2.positions.keys())
        .collect();
    for key in keys {
        let was = before.s2.positions.get(key).map_or([0, 0], |p| p.due);
        let is = after.s2.positions.get(key).map_or([0, 0], |p| p.due);
        let Some(m) = after.markets.get(&key.1) else {
            continue;
        };
        for (t, token) in [m.base, m.quote].into_iter().enumerate() {
            let own_claim = claims == Some(key.1) && key.0 == sender;
            // What its cover steps left owed: each step's excess, less what was sent.
            let steps = out
                .more
                .covers
                .iter()
                .filter(|c| c.account == key.0 && c.market == key.1 && c.t == t);
            let mut owed_by_steps = 0u64;
            let mut sent: u64 = out
                .transfers
                .iter()
                .filter(|x| {
                    x.data.w == "cover"
                        && x.token == token
                        && x.from == Address::pool(key.1)
                        && x.to == Address::margin(&key.0, key.1)
                })
                .map(|x| x.amount)
                .sum();
            for c in steps {
                let excess = c.raised.saturating_sub(c.debt);
                if sent >= excess {
                    sent -= excess;
                } else if sent == 0 {
                    owed_by_steps += excess;
                } else {
                    return fail(format!(
                        "I19: {} market {} token {t}: a cover step's excess of {excess} was paid in part ({sent})",
                        key.0, key.1
                    ));
                }
            }
            if is[t] < was[t] {
                if !own_claim || is[t] != 0 || paid[t] != was[t] - owed_by_steps.min(was[t]) {
                    return fail(format!(
                        "I19: {} market {} token {t}: due from the pool fell {} -> {} (paid {}) in {action:?} of {sender}: it falls only in its owner's `claimDue`, whole",
                        key.0, key.1, was[t], is[t], paid[t]
                    ));
                }
                continue;
            }
            if own_claim && paid[t] != 0 {
                return fail(format!(
                    "I19: {sender} was paid {} of token {t} as due and its figure did not fall",
                    paid[t]
                ));
            }
            let rise = is[t] - was[t];
            let interest = rise.checked_sub(owed_by_steps);
            let own_leaving = key.0 == sender && Some(key.1) == named && leaves;
            if interest.is_none() || (interest != Some(0) && !own_leaving) {
                return fail(format!(
                    "I19: {} market {} token {t}: due from the pool rose by {rise} in {action:?} of {sender}; its cover steps left {owed_by_steps} owed",
                    key.0, key.1
                ));
            }
        }
    }
    Ok(())
}

/// Rule 18s, worked again from the state before and the slices the action
/// ran: how each slice was split over the generations, what it put aside for
/// each, and what that did to `qacc` and the remainder. Then rule 18's
/// promise to a leaver: only a slice changes what another account's request
/// is worth, and a slice credits every stake unit of a generation alike.
fn queue_step(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    let part = |v: u64, n: u64, t: u64| mul_div_floor(v, n, t) as u64;
    // The actions of a leaver: only they end a row, and so a generation.
    let leavers = matches!(
        action,
        Action::ExitPool { .. }
            | Action::Two(Action2::ClaimExit { .. })
            | Action::Two(Action2::CancelExit { .. })
    );
    for (id, b2) in &before.s2.markets {
        let Some(a2) = after.s2.markets.get(id) else {
            continue;
        };
        // C1's order: C4 before C5. The clock step's slice finds the pool as
        // the block found it, with that step's interest (the pot's part of
        // it) already in the fee pots.
        let pot_interest = |tok: usize| {
            let was = &b2.debt[tok];
            let started = after.s2.is_open(bit::BORROW) && was.stepped < after.s2.borrow_since;
            let rate = if started {
                b2.params.rate_initial_ppm
            } else {
                was.rate
            };
            let i = if a2.time > b2.time {
                crate::debt::interest(
                    was.sd,
                    rate,
                    a2.time - b2.time,
                    b2.params.accrue_max,
                    was.icarry,
                )
                .0
            } else {
                0
            };
            let i = charged(before, *id, tok, a2.time, i);
            (
                i,
                i - crate::debt::lenders_part(i, b2.params.equity_cut_ppm, was.lin, was.sd),
            )
        };
        // (What C4 charged of the token, and the pot's part of it.)
        let interest_charged = |tok: usize| pot_interest(tok).0;
        let pot_interest = |tok: usize| pot_interest(tok).1;
        // What the slices took out of the fee pots, and what generations that went left to them.
        let (mut pot_out, mut dust) = ([0u64; 2], [0u64; 2]);
        let legs: Vec<&crate::stage2::SliceLeg> =
            out.more.slices.iter().filter(|l| l.market == *id).collect();
        // The generations as the slices found them, one slice after another.
        let mut gens = b2.queue.gens.clone();
        let mut at = 0;
        while at < legs.len() {
            let first = legs[at];
            let mut end = at;
            while end < legs.len()
                && (
                    legs[end].net,
                    legs[end].of,
                    legs[end].pool,
                    legs[end].waiting,
                ) == (first.net, first.of, first.pool, first.waiting)
                && (end == at || legs[end].generation > legs[end - 1].generation)
            {
                end += 1;
            }
            // (Under the leaver's-wait trial, a model-only switch, a request leaves by a
            // slice of its own generation alone: the leg says so by what it found waiting.)
            let alone = before.s2.leaver != crate::stage2::LeaverTrial::Off
                && first.net
                && end == at + 1
                && first.waiting == first.qr as u128;
            let live: Vec<(u32, u64)> = gens
                .iter()
                .filter(|(g, gen)| gen.qr > 0 && (!alone || **g == first.generation))
                .map(|(g, gen)| (*g, gen.qr))
                .collect();
            let waiting: u128 = live.iter().map(|(_, qr)| *qr as u128).sum();
            let (x, fx, y, fy, t) = first.pool;
            if !first.net
                && (x, fx, y, fy, t)
                    != (
                        before.markets[id].x,
                        before.markets[id].fx + pot_interest(0),
                        before.markets[id].y,
                        before.markets[id].fy + pot_interest(1),
                        before.markets[id].t,
                    )
            {
                return fail(format!("18s: market {id}: the slice of the clock step was not taken from the pool as the block found it"));
            }
            if waiting != first.waiting || first.of as u128 > waiting {
                return fail(format!(
                    "18s: market {id}: a slice of {} shares with {waiting} waiting (it says {})",
                    first.of, first.waiting
                ));
            }
            // Pro rata to the shares waiting; what cannot be split, a share each to the oldest first.
            let mut left = first.of
                - live
                    .iter()
                    .map(|(_, qr)| (first.of as u128 * *qr as u128 / waiting) as u64)
                    .sum::<u64>();
            let mut group = legs[at..end].iter();
            let mut next = group.next();
            for (g, qr) in &live {
                let mut want = (first.of as u128 * *qr as u128 / waiting) as u64;
                if left > 0 && want < *qr {
                    want += 1;
                    left -= 1;
                }
                let got = match next {
                    Some(leg) if leg.generation == *g => {
                        let leg = *leg;
                        next = group.next();
                        let gen = gens.get_mut(g).expect("generation");
                        if (leg.qr, leg.qs) != (gen.qr, gen.qs) {
                            return fail(format!("18s: market {id} generation {g}: the slice found QR {} and QS {}; they were {} and {}", leg.qr, leg.qs, gen.qr, gen.qs));
                        }
                        for (tk, (r, f)) in [(x, fx), (y, fy)].into_iter().enumerate() {
                            // Every share a slice retires is paid for at the pool's figures.
                            let pay =
                                part(r, leg.shares, t) as u128 + part(f, leg.shares, t) as u128;
                            if leg.pay[tk] as u128 != pay {
                                return fail(format!("18s: market {id} generation {g} token {tk}: {} shares were retired and {} put aside; the pool's figures give {pay}", leg.shares, leg.pay[tk]));
                            }
                            pot_out[tk] += part(f, leg.shares, t);
                            let (step, rem) = w(leg.pay[tk])
                                .shl(QACC_BITS)
                                .add(gen.rem[tk])
                                .divrem(w(gen.qs));
                            gen.acc[tk] = gen.acc[tk].add(step);
                            gen.rem[tk] = rem;
                        }
                        gen.qr = gen.qr.saturating_sub(leg.shares);
                        leg.shares
                    }
                    _ => 0,
                };
                if got != want {
                    return fail(format!("18s: market {id}: of a slice of {} shares generation {g} gave {got}; pro rata to its {qr} of {waiting} waiting, the oldest first for what cannot be split, it gives {want}", first.of));
                }
            }
            if next.is_some() {
                return fail(format!(
                    "18s: market {id}: a slice was taken from a generation where nothing waits"
                ));
            }
            at = end;
        }
        // What the slices alone make of every generation, against what is there.
        for (g, want) in &gens {
            let had_row = before
                .s2
                .exits
                .get(&(sender.to_string(), *id))
                .is_some_and(|e| e.g == *g);
            match a2.queue.gens.get(g) {
                Some(gen) => {
                    for t in 0..2 {
                        if gen.acc[t] != want.acc[t] {
                            return fail(format!("18s: market {id} generation {g} token {t}: `qacc` is {}; the slices of this step, each credited to every stake unit alike, give {}", gen.acc[t], want.acc[t]));
                        }
                        // The remainder moves by the slices, and by under an atom when a row of the sender had its earnings written down.
                        let most = if had_row { want.rem[t].add(w(1u64).shl(QACC_BITS)) } else { want.rem[t].add(w(1u64)) };
                        if gen.rem[t] < want.rem[t] || gen.rem[t] >= most {
                            return fail(format!("18s: market {id} generation {g} token {t}: the remainder is {}; the slices leave {}", gen.rem[t], want.rem[t]));
                        }
                    }
                }
                None if !had_row || !leavers => return fail(format!("rule 18: market {id} generation {g} went in {action:?} of {sender}, who had no row in it or did not ask to leave")),
                None => {
                    // Its last row went: what it leaves to the fee pot is its
                    // remainder with the part of an atom that row's floor
                    // left, and that is whole atoms: every other 2^-160 of
                    // what was put aside for it was paid to a row.
                    let e = &before.s2.exits[&(sender.to_string(), *id)];
                    for t in 0..2 {
                        let Some((_, left)) = exit_earned(e.stake, want.acc[t], e.acc0[t]) else {
                            return fail(format!("market {id} queue generation {g}: an exit's earnings do not fit"));
                        };
                        let units = want.rem[t].add(left);
                        let atoms = units.shr(QACC_BITS);
                        if atoms.shl(QACC_BITS) != units {
                            return fail(format!("I12: market {id} generation {g} token {t}: its last row went and a part of an atom of what was put aside is in no row"));
                        }
                        dust[t] += atoms.to_u64().ok_or("the rounding of a generation does not fit an amount")?;
                    }
                }
            }
        }
        // I12, THE FEE POT IN A LEAVER'S STEP (run 5, 19 Dec: also where the action's clock
        // step was followed by K1, K1c): nothing a slice put aside reaches the fee pot but
        // that rounding, and beside it only what the rules name:
        //   pot after + what the slices took of it
        //     = pot before + the dust of generations that went + the pot's part of C4's interest
        //       + for every cover step whose COLLATERAL is the token: fee + penalty - reward + dust
        //       + what was repaid of the token less what `SD` fell by (M2's rounding);
        // repaid: a cover step's `min(raised, debt)` and every look's repayment (MARGIN ->
        // POOL, `repay`); `SD` fell by `SD before + interest charged - SD after` (a leaver's
        // step borrows nothing). (Not where K6 booked a loss: that takes from the pot, and
        // exists by hand only.)
        let cover_legs: Vec<&crate::stage2::CoverLeg> =
            out.more.covers.iter().filter(|c| c.market == *id).collect();
        if leavers && before.s2.is_open(bit::QUEUE) && cover_legs.iter().all(|c| c.loss == 0) {
            let (b, a) = (&before.markets[id], &after.markets[id]);
            let tokens = [b.base, b.quote];
            for (t, (was, is)) in [(b.fx, a.fx), (b.fy, a.fy)].into_iter().enumerate() {
                let of_covers: u128 = cover_legs
                    .iter()
                    .filter(|c| 1 - c.t == t)
                    .map(|c| {
                        (c.fee as u128 + c.penalty as u128 + c.dust as u128) - c.reward as u128
                    })
                    .sum();
                let repaid: u128 = cover_legs
                    .iter()
                    .filter(|c| c.t == t)
                    .map(|c| c.raised.min(c.debt) as u128)
                    .sum::<u128>()
                    + out
                        .transfers
                        .iter()
                        .filter(|x| {
                            x.data.w == "repay"
                                && x.data.mk == *id
                                && x.token == tokens[t]
                                && x.from.is_margin()
                        })
                        .map(|x| x.amount as u128)
                        .sum::<u128>();
                let fell = (b2.debt[t].sd as u128 + interest_charged(t) as u128)
                    .checked_sub(a2.debt[t].sd as u128)
                    .ok_or_else(|| format!("I12: market {id} token {t}: SD rose in a leaver's step by more than the interest"))?;
                let rounding = repaid.checked_sub(fell).ok_or_else(|| {
                    format!("I12: market {id} token {t}: SD fell by {fell} in a leaver's step and {repaid} was repaid")
                })?;
                if is as u128 + pot_out[t] as u128
                    != was as u128
                        + dust[t] as u128
                        + pot_interest(t) as u128
                        + of_covers
                        + rounding
                {
                    return fail(format!("I12: market {id} token {t}: the fee pot went from {was} to {is} in {action:?}; the slices took {} and the generations that went leave {}; covers bring {of_covers}, repayments' rounding {rounding}", pot_out[t], dust[t]));
                }
            }
        }
        for (g, gen) in &a2.queue.gens {
            if gens.contains_key(g) {
                continue;
            }
            // A new generation: it starts with nothing, and there are never more with shares waiting than the parameter says.
            if (gen.acc, gen.rem) != ([W::ZERO; 2], [W::ZERO; 2]) {
                return fail(format!(
                    "rule 18: market {id}: the new generation {g} starts with something put aside"
                ));
            }
            if a2.queue.live().len() as u32 > b2.params.exit_generations_max
                && before.s2.leaver == crate::stage2::LeaverTrial::Off
            {
                return fail(format!("rule 18: market {id}: {} generations hold waiting shares; `exit_generations_max` is {}", a2.queue.live().len(), b2.params.exit_generations_max));
            }
        }
    }
    // Nobody's waiting shares fall but by a slice of their generation (or their own action).
    for (key, e) in &before.s2.exits {
        if key.0 == sender
            || out
                .more
                .slices
                .iter()
                .any(|l| l.market == key.1 && l.generation == e.g)
        {
            continue;
        }
        let (Some((was, _)), Some((is, _))) = (
            before.s2.exit_figures(&key.0, key.1),
            after.s2.exit_figures(&key.0, key.1),
        ) else {
            continue;
        };
        if is < was {
            return fail(format!("rule 18: the waiting shares of {} in market {} fell from {was} to {is} with no slice of their generation", key.0, key.1));
        }
    }
    Ok(())
}
