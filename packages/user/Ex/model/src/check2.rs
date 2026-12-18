//! Stage 2's invariants (actions-2.md section 2), as far as the sub-stages
//! built reach: I1' and I5' (called from check.rs, where I1 and I5 stood),
//! I7, I9, I10 with S2, I12, I13, I14, I15. `check::check_invariants` runs
//! them after every step.
//!
//! I8: `walk` is the walk over every position that vectors-2.md asks the
//! model to run after every step. In THIS build no rule can make a debt, so
//! the walk has nothing to judge: it holds that no position owes anything
//! (and fails if one does), and `R[t] >= SD[t]` holds with `SD = 0`. The
//! line (M3) and the liquidate-all measure come with 2c and 2d.

use crate::clock;
use crate::ledger::{kind, Address};
use crate::math::{earned, MAX_LEVELS_MOST};
use crate::model::{Action, Answer, Model, Outcome};
use crate::params::{bit, PPM};
use crate::stage2::Action2;
use crate::wide::w;
use crate::Faults;

fn fail<T>(text: String) -> Result<T, String> {
    Err(text)
}

/// I1': what the POOL row of a market holds beside `R + F`, per token:
/// `- SD + OWED + EXITDUE - LOST`.
pub fn pool_more(m: &Model, market: u32) -> [i128; 2] {
    let Some(m2) = m.s2.markets.get(&market) else { return [0, 0] };
    [0, 1].map(|t| {
        let d = &m2.debt[t];
        d.owed as i128 + d.exit_due as i128 - d.sd as i128 - d.lost as i128
    })
}

/// I5': the shares slices retired and nobody has burnt yet.
pub fn retired(m: &Model, market: u32) -> u64 {
    m.s2.markets.get(&market).map_or(0, |m2| m2.queue.retired)
}

/// Whether a row of `ex` of a kind stage 2 adds is one the model knows.
pub fn known_row(m: &Model, a: &Address, token: u32) -> bool {
    let Some(mk) = m.markets.get(&(a.tag as u32)) else { return false };
    match a.kind {
        kind::MARGIN => token == mk.base || token == mk.quote,
        kind::QUEUE => token == mk.share_token,
        _ => false,
    }
}

/// The market a stage 2 action names.
pub fn named(action: &Action) -> Option<u32> {
    match action {
        Action::ToMargin { market, .. } | Action::ToSpot { market, .. } | Action::WithdrawMargin { market, .. } => Some(*market),
        Action::Two(a) => a.market(),
        _ => None,
    }
}

/// I8's walk: every position inside its line, or its side's weakest not.
/// Answers how many positions it looked at. See the head of this file: it
/// is trivial while nothing can be owed.
pub fn walk(m: &Model) -> Result<usize, String> {
    for ((account, market), p) in &m.s2.positions {
        if p.ds != [0, 0] {
            return fail(format!("I8: {account} owes in market {market}, and this build has no rule that lends"));
        }
    }
    Ok(m.s2.positions.len())
}

/// What must hold of any state.
pub fn check_state(m: &Model) -> Result<(), String> {
    let (l, s) = (&m.ledger, &m.s2);
    if s.open & !s.built != 0 {
        return fail(format!("rule 20: open {} holds a part that is not built ({})", s.open, s.built));
    }
    let has = |part: u32| s.open & part == part;
    if (has(bit::BORROW) && !has(bit::BAND | bit::COVER | bit::QUEUE)) || (has(bit::LEND) && !has(bit::BORROW)) || (s.open & (bit::SUPPORT | bit::CLOSE | bit::REST) != 0 && !has(bit::COVER)) {
        return fail(format!("rule 20: open {} lacks a part another part needs", s.open));
    }
    if !s.defaults.valid(MAX_LEVELS_MOST, Faults::NONE) {
        return fail("rule 21: the defaults are not valid params".into());
    }
    if s.markets.len() != m.markets.len() {
        return fail("a market without its stage 2 figures".into());
    }
    for (id, mk) in &m.markets {
        let m2 = s.markets.get(id).ok_or(format!("market {id}: no stage 2 figures"))?;
        if !m2.params.valid(MAX_LEVELS_MOST, Faults::NONE) {
            return fail(format!("rule 21: market {id}: params that `bad params` refuses"));
        }
        // I7, I8: nothing is owed in this build.
        for (t, d) in m2.debt.iter().enumerate() {
            if (d.sd, d.ds, d.owed, d.a, d.lin, d.lost, d.icarry) != (0, 0, 0, 0, 0, 0, 0) {
                return fail(format!("I7: market {id} token {t}: a figure of debt moved, and this build has no rule that lends"));
            }
            if [mk.x, mk.y][t] < d.sd {
                return fail(format!("I8: market {id} token {t}: the reserve is under what is lent"));
            }
        }
        // I5', the queue's row.
        let q = &m2.queue;
        let waiting = q.open().map_or(0, |g| q.gens[&g].qr);
        let row = l.balance(&Address::queue(*id), mk.share_token);
        if row as u128 != waiting as u128 + q.retired as u128 {
            return fail(format!("I5': market {id}: QUEUE row {row}, waiting {waiting} + retired {}", q.retired));
        }
        // The queue's own consistency, and I12.
        let mut due = [0u128; 2];
        let mut rows = 0;
        for (g, gen) in &q.gens {
            if gen.open != (*g == q.qg && gen.qr > 0) {
                return fail(format!("market {id} queue generation {g}: open = {}, QR = {}, newest {}", gen.open, gen.qr, q.qg));
            }
            let mine: Vec<&crate::stage2::Exit> = s.exits.iter().filter(|((_, market), e)| market == id && e.g == *g).map(|(_, e)| e).collect();
            if mine.len() != gen.n as usize || mine.is_empty() {
                return fail(format!("market {id} queue generation {g}: {} rows, counted {} (a generation without rows is swept)", mine.len(), gen.n));
            }
            let stake: u128 = mine.iter().map(|e| e.stake).sum();
            if (gen.open && stake != gen.qs) || stake > gen.qs {
                return fail(format!("market {id} queue generation {g}: stakes {stake}, QS {}", gen.qs));
            }
            rows += gen.n;
            for t in 0..2 {
                due[t] += gen.due[t] as u128;
                let mut may = 0u128;
                for e in &mine {
                    let had = earned(e.stake, gen.acc[t], e.acc0[t]).ok_or("an exit's earnings do not fit")?;
                    may += (had.checked_sub(e.taken[t]).ok_or(format!("market {id}: an exit took more than it earned"))? as u128) + e.owed[t] as u128;
                }
                if may > gen.due[t] as u128 {
                    return fail(format!("I12: market {id} queue generation {g} token {t}: its rows may claim {may}, {} was put aside", gen.due[t]));
                }
            }
        }
        if rows != q.rows {
            return fail(format!("market {id}: {rows} exit rows in its generations, counted {}", q.rows));
        }
        for t in 0..2 {
            if due[t] != m2.debt[t].exit_due as u128 {
                return fail(format!("I12: market {id} token {t}: EXITDUE {}, the generations hold {}", m2.debt[t].exit_due, due[t]));
            }
        }
        if q.rows == 0 && q.retired != 0 {
            return fail(format!("market {id}: {} retired shares and no exit row to burn them", q.retired));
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
            return fail(format!("rule 22: the row {a} of token {token} stands on terms {:#x}, not {want:#x}", row.terms));
        }
    }
    for ((account, market), e) in &s.exits {
        if !s.markets.get(market).is_some_and(|m2| m2.queue.gens.contains_key(&e.g)) {
            return fail(format!("the exit of {account} in market {market} is in no generation"));
        }
    }
    for ((account, market), p) in &s.positions {
        let mk = m.markets.get(market).ok_or("a position of no market")?;
        if *p == Default::default() {
            return fail(format!("the position of {account} in market {market} is empty and kept"));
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
        if p.ds != [0, 0] && p.lend_orders > 0 {
            return fail(format!("I15: {account} both owes and lends in market {market}"));
        }
    }
    walk(m).map(|_| ())
}

/// I13: the most transfers an action of stage 2 may send (section 6).
fn most_transfers(before: &Model, action: &Action) -> Option<usize> {
    let l = before.max_levels as usize;
    Some(match action {
        Action::ToMargin { .. } => 2,
        Action::ToSpot { .. } | Action::WithdrawMargin { .. } => 1,
        Action::Take { mode, .. } if *mode != 0 => l + 5,
        Action::ExitPool { .. } if before.s2.is_open(bit::QUEUE) => 1,
        Action::Two(a) => match a {
            Action2::OpenMargin { .. } | Action2::Poke { .. } | Action2::SetOpen { .. } | Action2::SetParams { .. } => 0,
            Action2::Credit { .. } => 2,
            Action2::ClaimExit { .. } => 3,
            Action2::CancelExit { .. } => 4,
        },
        _ => return None,
    })
}

/// What must hold of one accepted step. `named`: the market the action names.
pub fn check_step(before: &Model, sender: &str, action: &Action, after: &Model, out: &Outcome, named: Option<u32>) -> Result<(), String> {
    let own = matches!(action, Action::TokensTransfer { .. } | Action::TokensSetReject { .. });
    let margin_mode = matches!(action, Action::Take { mode, .. } if *mode != 0);
    let moves = matches!(action, Action::ToMargin { .. } | Action::ToSpot { .. });
    let sets_open = matches!(action, Action::Two(Action2::SetOpen { .. }));
    let sets_params = matches!(action, Action::Two(Action2::SetParams { .. }));
    // S2, I10: by the transfers.
    for t in &out.transfers {
        if t.from.is_margin() && t.from.beneficiary != sender {
            return fail(format!("S2: {} was debited in an action of {sender}", t.from));
        }
        let margin = t.from.is_margin() || t.to.is_margin();
        let spot = t.from.is_spot() || t.to.is_spot();
        if margin_mode && spot {
            return fail(format!("I10: a take in margin mode named the spot row {} -> {}", t.from, t.to));
        }
        if margin && spot && !moves {
            return fail(format!("I10: {} -> {}: only rule 12 moves between SPOT and MARGIN", t.from, t.to));
        }
        if margin && !margin_mode && !matches!(action, Action::ToMargin { .. } | Action::ToSpot { .. } | Action::WithdrawMargin { .. } | Action::Two(_)) {
            return fail(format!("I10: {action:?} is no action of the margin account and named {} -> {}", t.from, t.to));
        }
    }
    // S2, by the rows: a margin row falls only inside an action of `ex` sent
    // by its beneficiary that names its market; a queue row changes only in
    // an action that names its market.
    let keys: std::collections::BTreeSet<_> = before.ledger.rows.keys().chain(after.ledger.rows.keys()).collect();
    for (a, token) in keys {
        let (was, is) = (before.ledger.balance(a, *token), after.ledger.balance(a, *token));
        if was == is {
            continue;
        }
        if a.is_margin() {
            if is < was && (own || a.beneficiary != sender) {
                return fail(format!("S2: {a} token {token} fell in {action:?} of {sender}"));
            }
            if !own && (a.beneficiary != sender || Some(a.tag as u32) != named) {
                return fail(format!("I10: {a} token {token} changed in {action:?} of {sender}"));
            }
        }
        if a.trustee == crate::EX && a.kind == kind::QUEUE && Some(a.tag as u32) != named {
            return fail(format!("the queue row {a} changed in an action that named market {named:?}"));
        }
    }
    // Nothing is done for another's position or exit, nor for a market the action does not name.
    for (key, p) in before.s2.positions.iter().chain(after.s2.positions.iter()) {
        if (key.0 != sender || Some(key.1) != named) && before.s2.positions.get(key) != after.s2.positions.get(key) {
            return fail(format!("I13: the position of {} in market {} changed in {action:?} of {sender} ({p:?})", key.0, key.1));
        }
    }
    for (key, e) in before.s2.exits.iter().chain(after.s2.exits.iter()) {
        if (key.0 != sender || Some(key.1) != named) && before.s2.exits.get(key) != after.s2.exits.get(key) {
            return fail(format!("I13: the exit of {} in market {} changed in {action:?} of {sender} ({e:?})", key.0, key.1));
        }
    }
    for (id, m2) in &after.s2.markets {
        let Some(b) = before.s2.markets.get(id) else { continue };
        if b != m2 && Some(*id) != named {
            return fail(format!("I13: the stage 2 figures of market {id} changed in an action that named {named:?}"));
        }
        if m2.time < b.time {
            return fail(format!("C1: the clock of market {id} went back"));
        }
        // C2, worked again from the state before: the average is fed the
        // price the earlier block left, for the whole gap, with the old window.
        let pool = &before.markets[id];
        let want = if m2.time > b.time { clock::slow_after(b.slow, pool.x, pool.y, b.params.slow_window, m2.time - b.time) } else { b.slow };
        if m2.slow != want {
            return fail(format!("C2: market {id}: the average is {} after a gap of {} s; the pool as the earlier block left it gives {want}", m2.slow, m2.time - b.time));
        }
        if m2.params != b.params && !sets_params {
            return fail(format!("rule 21: the parameters of market {id} changed in {action:?}"));
        }
    }
    // Rules 20, 21: only `ex`, only by these two actions; MARGIN, BAND,
    // COVER and QUEUE are never cleared.
    if (sets_open || sets_params) && sender != crate::EX {
        return fail(format!("rule {}: {action:?} was accepted from {sender}", if sets_open { 20 } else { 21 }));
    }
    if (after.s2.open, after.s2.built) != (before.s2.open, before.s2.built) && !sets_open {
        return fail(format!("rule 20: the open parts changed in {action:?}"));
    }
    if after.s2.defaults != before.s2.defaults && !sets_params {
        return fail(format!("rule 21: the defaults changed in {action:?}"));
    }
    if before.s2.open & bit::KEPT & !after.s2.open != 0 {
        return fail(format!("rule 20: open went from {} to {}: a part that is never cleared was cleared", before.s2.open, after.s2.open));
    }
    // Rule 18: pro rata by stake. Nobody's waiting shares rise (beyond an
    // atom of rounding) but by their own request.
    for (key, e) in &before.s2.exits {
        let own_request = key.0 == sender && Some(key.1) == named && matches!(action, Action::ExitPool { .. });
        let (Some((was, _)), Some((is, _))) = (before.s2.exit_figures(&key.0, key.1), after.s2.exit_figures(&key.0, key.1)) else { continue };
        if !own_request && after.s2.exits.get(key).is_some_and(|a| a.g == e.g) && is > was + 1 {
            return fail(format!("rule 18: the waiting shares of {} in market {} rose from {was} to {is} in {action:?} of {sender}", key.0, key.1));
        }
    }
    // I9: equal after an action of the person that reads the position.
    let reads = margin_mode || matches!(action, Action::ToMargin { .. } | Action::ToSpot { .. } | Action::WithdrawMargin { .. } | Action::Two(Action2::Credit { .. }));
    if let (true, Some(id)) = (reads, named) {
        let Some(mk) = after.markets.get(&id) else {
            return fail(format!("I9: {action:?} of {sender} was accepted for market {id}, which does not exist"));
        };
        let held = after.s2.positions.get(&(sender.to_string(), id)).map_or([0, 0], |p| p.held);
        for (t, token) in [mk.base, mk.quote].into_iter().enumerate() {
            let row = after.ledger.balance(&Address::margin(sender, id), token);
            if row != held[t] {
                return fail(format!("I9: after {action:?} the margin row of {sender} holds {row} of token {token}, counted {}", held[t]));
            }
        }
    }
    // I12: what slices retire in a step is bounded by the rate over the time since the last.
    if let Some(id) = named {
        if let (Some(b), Some(a), Some(b2), Some(a2)) = (before.markets.get(&id), after.markets.get(&id), before.s2.markets.get(&id), after.s2.markets.get(&id)) {
            let minted = match (&out.result, action) {
                (Answer::Enter(r), Action::EnterPool { .. }) => r.shares,
                _ => 0,
            };
            let left = b.t as u128 + minted as u128 - a.t as u128;
            let stage1_exit = matches!(action, Action::ExitPool { .. }) && !before.s2.is_open(bit::QUEUE);
            let waiting = b2.queue.open().map_or(0, |g| b2.queue.gens[&g].qr);
            let most = if waiting == 0 {
                0
            } else {
                let p = b2.params;
                let gap = if a2.time > b2.time { (a2.time - b2.queue.paid_at).min(p.exit_gap_cap) } else { 0 };
                let by_rate = p.exit_rate_ppm as u128 * b.t as u128 * gap as u128 / (p.exit_day as u128 * PPM as u128);
                (by_rate + (gap > 0) as u128 + minted.min(waiting) as u128).min(waiting as u128)
            };
            if !stage1_exit && left > most {
                return fail(format!("I12: market {id}: {left} shares left the pool by slices in one step; the rate allows {most}"));
            }
            // 18s, worked again: what a slice does not pay as a whole share
            // is carried (unless it paid all that waited, or `exit_day` changed).
            if a2.time > b2.time && waiting > 0 && a2.queue.qg == b2.queue.qg && a2.params.exit_day == b2.params.exit_day {
                let p = b2.params;
                let gap = (a2.time - b2.queue.paid_at).min(p.exit_gap_cap);
                let num = p.exit_rate_ppm as u128 * b.t as u128 * gap as u128 + b2.queue.qcarry as u128;
                let den = p.exit_day as u128 * PPM as u128;
                let want = if num / den > waiting as u128 { 0 } else { num % den };
                if a2.queue.qcarry as u128 != want {
                    return fail(format!("18s: market {id}: the queue carries {} of {den}; the slice leaves {want}", a2.queue.qcarry));
                }
            }
        }
    }
    // I13: the transfers of an action.
    if let Some(most) = most_transfers(before, action) {
        if out.transfers.len() > most {
            return fail(format!("I13: {action:?} sent {} transfers; at most {most}", out.transfers.len()));
        }
    }
    // I14: no pool leg ends beyond the band on the side it moved to.
    for leg in &out.more.pool_legs {
        let Some(m2) = after.s2.markets.get(&leg.market) else { continue };
        let ((x0, y0), (x1, y1)) = (leg.before, leg.after);
        if (leg.buy && x1 < m2.debt[0].sd) || (!leg.buy && y1 < m2.debt[1].sd) {
            return fail(format!("I8: a pool leg of market {} paid out what is lent", leg.market));
        }
        let speed = m2.params.speed_ppm as u64;
        if !after.s2.is_open(bit::BAND) || speed == 0 {
            continue;
        }
        let [rb, rq] = clock::ref_reserves(x0, y0, m2.slow);
        let (price, reference) = (w(y1).mul(w(rb)).mul(w(PPM)), w(x1).mul(w(rq)));
        let beyond = if leg.buy { price > reference.mul(w(PPM + speed)) } else { price < reference.mul(w(PPM - speed.min(PPM))) };
        if beyond {
            return fail(format!("I14: a pool leg of market {} ended at ({x1}, {y1}), beyond the band of {speed} ppm around the reference reserves ({rb}, {rq})", leg.market));
        }
    }
    Ok(())
}
