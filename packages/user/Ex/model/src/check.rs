//! The invariants of actions.md section 2 (I1 to I6, S1) and those the
//! work package adds: conservation per token, share value never falling,
//! no spot row debited outside its owner's action. A driver calls
//! `check_invariants` after every step.

use crate::ledger::{kind, Address, EX};
use crate::math::*;
use crate::model::{Action, Model, Outcome};
use crate::wide::w;
use std::collections::BTreeSet;

fn fail<T>(text: String) -> Result<T, String> {
    Err(text)
}

/// What must hold of any state.
pub fn check_state(m: &Model) -> Result<(), String> {
    let l = &m.ledger;
    for (id, mk) in &m.markets {
        // I1, and what stage 2 makes of it (I1': less what is lent, plus what
        // is owed to lenders and leavers, less what was lost).
        let more = crate::check2::pool_more(m, *id);
        if l.balance(&Address::pool(*id), mk.base) as i128 != mk.x as i128 + mk.fx as i128 + more[0]
            || l.balance(&Address::pool(*id), mk.quote) as i128
                != mk.y as i128 + mk.fy as i128 + more[1]
        {
            return fail(format!(
                "I1: market {id}: pool rows differ from reserves plus pot"
            ));
        }
        // I6.
        if (mk.x as u128) < min_x(mk.bp) || mk.y < MIN_Y {
            return fail(format!("I6: market {id}: a reserve is under its minimum"));
        }
        // I3.
        let mut due = [0u128; 2];
        for (key, level) in m.levels.range((*id, 0, 0)..=(*id, 1, u32::MAX)) {
            for g in level.gens.values() {
                due[if key.1 == BID { 0 } else { 1 }] += g.due as u128;
            }
        }
        for (i, token) in [mk.base, mk.quote].into_iter().enumerate() {
            let row = l.balance(&Address::paid(*id), token);
            if row != mk.unclaimed[i] || due[i] != row as u128 {
                return fail(format!(
                    "I3: market {id}: PAID row {row}, unclaimed {}, sum of due {}",
                    mk.unclaimed[i], due[i]
                ));
            }
        }
        // I5 (I5': shares a slice retired are burnt at their owner's claim).
        if l.tokens[&mk.share_token].supply != mk.t as u128 + crate::check2::retired(m, *id) as u128
        {
            return fail(format!(
                "I5: market {id}: supply of the share token is not T"
            ));
        }
    }
    // The book is never crossed: every resting order was tested against the other side (TS 6, H1).
    for id in m.markets.keys() {
        if let (Some((bid, _)), Some((ask, _))) = (m.best(*id, BID), m.best(*id, ASK)) {
            if bid.2 >= ask.2 {
                return fail(format!("market {id}: the book is crossed"));
            }
        }
    }
    // I2, and the book's own consistency.
    for (key, level) in &m.levels {
        let mk = m.markets.get(&key.0).ok_or("a level of no market")?;
        let token = if key.1 == BID { mk.quote } else { mk.base };
        let sum: u128 = level.gens.values().map(|g| g.r as u128).sum();
        if l.balance(&Address::level(key.0, key.1, key.2), token) as u128 != sum {
            return fail(format!("I2: level {key:?}: row differs from the sum of R"));
        }
        if level.gens.values().filter(|g| g.open).count() > 1 {
            return fail(format!("level {key:?}: two open generations"));
        }
        for (g, gen) in &level.gens {
            let mine: Vec<u64> = m
                .orders
                .iter()
                .filter(|(_, o)| (o.market, o.side, o.price.rank()) == *key && o.g == *g)
                .map(|(id, _)| *id)
                .collect();
            if mine.len() != gen.n as usize {
                return fail(format!("level {key:?} generation {g}: order count"));
            }
            if mine.is_empty() {
                // E5 (list 12): the last order's leaving sweeps a generation, open or closed, and removes it.
                return fail(format!(
                    "E5: level {key:?} generation {g}: without orders, and not swept"
                ));
            }
            if gen.open && mine.iter().map(|id| m.orders[id].s).sum::<u128>() != gen.s {
                return fail(format!("level {key:?} generation {g}: shares"));
            }
            let (mut left, mut owed) = (0u128, 0u128);
            for id in &mine {
                let (r, c) = m.order_figures(*id).unwrap();
                left += r as u128;
                owed += c.ok_or("claimable does not fit")? as u128;
            }
            if left > gen.r as u128 {
                return fail(format!(
                    "I2: level {key:?} generation {g}: orders are owed more than R"
                ));
            }
            if owed > gen.due as u128 {
                return fail(format!(
                    "I3: level {key:?} generation {g}: orders can claim more than its due"
                ));
            }
        }
    }
    for ((a, token), row) in &l.rows {
        // I4.
        if *a == Address::issuer() && row.amount != 0 {
            return fail(format!("I4: ISSUER holds {} of token {token}", row.amount));
        }
        // No row of `ex` that the model does not know.
        if a.trustee == EX {
            let known = match a.kind {
                kind::OWN | kind::SPOT => true,
                kind::POOL | kind::PAID => m
                    .markets
                    .get(&(a.tag as u32))
                    .is_some_and(|mk| *token == mk.base || *token == mk.quote),
                kind::LEVEL => m.levels.contains_key(&(
                    (a.tag >> 32) as u32,
                    (a.tag >> 24) as u8,
                    a.tag as u32 & 0xff_ffff,
                )),
                _ => crate::check2::known_row(m, a, *token),
            };
            if !known {
                return fail(format!("a row the model does not know: {a} token {token}"));
            }
        }
    }
    // Conservation: every atom issued is in exactly one row.
    for (id, t) in &l.tokens {
        if l.total(*id) != t.supply {
            return fail(format!(
                "conservation: token {id}: rows hold {}, issued {}",
                l.total(*id),
                t.supply
            ));
        }
    }
    crate::check2::check_state(m)
}

/// What must hold of one accepted step.
pub fn check_step(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    // S1 (I4), by the transfers and by the rows.
    for t in &out.transfers {
        if t.amount == 0 {
            return fail("a transfer of nothing".into());
        }
        if t.from.is_spot() && t.from.beneficiary != sender {
            return fail(format!(
                "S1: {} was debited in an action of {sender}",
                t.from
            ));
        }
    }
    for ((a, token), row) in &before.ledger.rows {
        if a.is_spot() && a.beneficiary != sender && after.ledger.balance(a, *token) < row.amount {
            return fail(format!(
                "S1: {a} token {token} fell in an action of {sender}"
            ));
        }
    }
    // Rule 4b is a read: nothing changes, nothing is sent, nothing is said.
    if matches!(action, Action::InProportion { .. })
        && (before != after || !out.transfers.is_empty() || !out.events.is_empty())
    {
        return fail("4b: a read changed something, sent a transfer or an event".into());
    }
    // I6: no row of another market changes.
    let mut touched = BTreeSet::new();
    for (id, mk) in &after.markets {
        if before.markets.get(id) != Some(mk) {
            touched.insert(*id);
        }
    }
    let keys: BTreeSet<_> = before
        .ledger
        .rows
        .keys()
        .chain(after.ledger.rows.keys())
        .collect();
    for (a, token) in keys {
        if let Some(mk) = a.market() {
            if before.ledger.balance(a, *token) != after.ledger.balance(a, *token) {
                touched.insert(mk);
            }
        }
    }
    for (key, level) in &after.levels {
        if before.levels.get(key) != Some(level) {
            touched.insert(key.0);
        }
    }
    let named = match action {
        Action::EnterPool { market, .. }
        | Action::ExitPool { market, .. }
        | Action::CancelAll { market }
        | Action::Take { market, .. } => Some(*market),
        Action::PlaceLimit(o) => Some(o.market),
        Action::Cancel { order }
        | Action::Claim { order }
        | Action::Two(crate::stage2::Action2::GiveNotice { order })
        | Action::Two(crate::stage2::Action2::EndNotice { order }) => {
            before.orders.get(order).map(|o| o.market)
        }
        Action::CreateMarket { .. } => Some(before.next_market),
        other => crate::check2::named(other),
    };
    if touched.iter().any(|mk| Some(*mk) != named) {
        return fail(format!(
            "I6: the action named market {named:?} and changed {touched:?}"
        ));
    }
    // Share value: the pool's size per share, and the pot per share, never fall.
    for (id, a) in &after.markets {
        let Some(b) = before.markets.get(id) else {
            continue;
        };
        if out.more.losses.iter().any(|(mk, ..)| mk == id) {
            // K6 (stage 2): a debt nobody's collateral paid is the pool's loss, its pot first.
            continue;
        }
        let (t0, t1) = (w(b.t), w(a.t));
        if w(a.x).mul(w(a.y)).mul(t0).mul(t0) < w(b.x).mul(w(b.y)).mul(t1).mul(t1) {
            return fail(format!(
                "share value: market {id}: sqrt(X*Y) per share fell"
            ));
        }
        if w(a.fx).mul(t0) < w(b.fx).mul(t1) || w(a.fy).mul(t0) < w(b.fy).mul(t1) {
            return fail(format!("share value: market {id}: the pot per share fell"));
        }
        if a.t == b.t && w(a.x).mul(w(a.y)) < w(b.x).mul(w(b.y)) {
            return fail(format!("I6: market {id}: X*Y fell"));
        }
    }
    crate::check2::check_step(before, sender, action, after, out, named)
}

/// Everything, after one accepted step.
pub fn check_invariants(
    before: &Model,
    sender: &str,
    action: &Action,
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    check_step(before, sender, action, after, out)?;
    check_state(after)
}
