//! Stage 2's invariants (actions-2.md section 2), as far as this build
//! reaches (the clock, the band, the gradual pool exit): I1' and I5' (called
//! from check.rs, where I1 and I5 stood), I12, I13, I14, with rules 18, 20
//! and 21. `check::check_invariants` runs them after every step.
//!
//! 20 Dec: the invariants of the old stage 2 margin (I7 to I11, I15 to I19,
//! S2) left with it; they are readable at 46ddd102b8.

use crate::clock;
use crate::ledger::{kind, Address};
use crate::math::mul_div_floor;
use crate::model::{Action, Answer, Model, Outcome};
use crate::params::{bit, PPM};
use crate::stage2::{exit_earned, Action2, QACC_BITS, QS_LIMIT};
use crate::wide::{w, W};

fn fail<T>(text: String) -> Result<T, String> {
    Err(text)
}

/// I1': what the POOL row of a market holds beside `R + F`, per token: `EXITDUE`.
pub fn pool_more(m: &Model, market: u32) -> [i128; 2] {
    let Some(m2) = m.s2.markets.get(&market) else {
        return [0, 0];
    };
    // Margin, part 2: less what the pool's row has lent (more, once interest is paid in).
    let mk = &m.markets[&market];
    let lent = [mk.base, mk.quote].map(|token| m.s2.margin.lent(market, token));
    // Covers by the group's record: less what the covered have not handed over
    // (`Book::owed`), and with what the row has yet to pass on to the PAID row
    // (`Book::paid_due`).
    let book = &m.s2.margin;
    let waits = [mk.base, mk.quote]
        .map(|token| book.paid_due(market, token) as i128 - book.owed(market, token));
    [0, 1].map(|t| m2.exit_due[t] as i128 - lent[t] + waits[t])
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
    (a.kind == kind::QUEUE && token == mk.share_token)
        || (a.kind == kind::MARGIN && (token == mk.base || token == mk.quote))
}

/// The market a stage 2 action names.
pub fn named(action: &Action) -> Option<u32> {
    match action {
        Action::Two(a) => a.market(),
        _ => None,
    }
}

/// What must hold of any state.
pub fn check_state(m: &Model) -> Result<(), String> {
    crate::margin::check_state(m)?;
    let (l, s) = (&m.ledger, &m.s2);
    if s.open & !s.built != 0 {
        return fail(format!(
            "rule 20: open {} holds a part that is not built ({})",
            s.open, s.built
        ));
    }
    if !s.defaults.valid() {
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
        if !m2.params.valid() {
            return fail(format!(
                "rule 21: market {id}: params that `bad params` refuses"
            ));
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
            if due[t] != m2.exit_due[t] as u128 {
                return fail(format!(
                    "I12: market {id} token {t}: EXITDUE {}, the generations hold {}",
                    m2.exit_due[t], due[t]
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
    // The queue's row stands on 0x21.
    for ((a, token), row) in &l.rows {
        if a.kind == kind::QUEUE
            && a.trustee == crate::EX
            && row.terms != crate::ledger::terms::QUEUE
        {
            return fail(format!(
                "the row {a} of token {token} stands on terms {:#x}, not {:#x}",
                row.terms,
                crate::ledger::terms::QUEUE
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
    Ok(())
}

/// I13: the most transfers an action of stage 2 may send (section 6).
fn most_transfers(before: &Model, action: &Action) -> Option<usize> {
    Some(match action {
        Action::ExitPool { .. } if before.s2.is_open(bit::QUEUE) => 1,
        // Rule 4c: the two amounts into the pool and the shares out.
        Action::EnterInProportion { .. } => 3,
        Action::Two(a) => match a {
            Action2::Poke { .. } | Action2::SetOpen { .. } | Action2::SetParams { .. } => 0,
            Action2::ClaimExit { .. } => 3,
            Action2::CancelExit { .. } => 4,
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
    let sets_open = matches!(action, Action::Two(Action2::SetOpen { .. }));
    let sets_params = matches!(action, Action::Two(Action2::SetParams { .. }));
    // A queue row changes only in an action that names its market.
    let keys: std::collections::BTreeSet<_> = before
        .ledger
        .rows
        .keys()
        .chain(after.ledger.rows.keys())
        .collect();
    for (a, token) in keys {
        if before.ledger.balance(a, *token) != after.ledger.balance(a, *token)
            && a.trustee == crate::EX
            && a.kind == kind::QUEUE
            && Some(a.tag as u32) != named
        {
            return fail(format!(
                "the queue row {a} changed in an action that named market {named:?}"
            ));
        }
    }
    // Nothing is done for another's exit, nor for a market the action does not name.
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
            // Rule 3: a market made by this action has its clock at its pool's own price,
            // and its running sum as if that price had stood since the sample began.
            let pool = &after.markets[id];
            let want = clock::Deviation::at(pool.x, pool.y, m2.time);
            if m2.slow != clock::slow_at(pool.x, pool.y) || m2.dev != want {
                return fail(format!("C2: market {id} is made with the average {} and the deviation's figures {:?}; its pool gives {} and {want:?}", m2.slow, m2.dev, clock::slow_at(pool.x, pool.y)));
            }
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
        // Margin, part 3: and it went with every purchase a forced cover made from the
        // pool, by the pool's own move (T `nc_note`).
        let want = out
            .more
            .cover_legs
            .iter()
            .filter(|leg| leg.market == *id)
            .fold(want, |at, leg| {
                at + ((clock::lq(leg.after.0, leg.after.1) - clock::lq(leg.before.0, leg.before.1))
                    << 16)
            });
        if m2.slow != want {
            return fail(format!("C2: market {id}: the average is {} after a gap of {} s; the pool as the earlier block left it gives {want}", m2.slow, m2.time - b.time));
        }
        let want = if m2.time > b.time {
            b.dev.after(pool.x, pool.y, b.time, m2.time)
        } else {
            b.dev
        };
        if m2.dev != want {
            return fail(format!("C2: market {id}: the deviation's figures are {:?} after a gap of {} s; the pool as the earlier block left it gives {want:?}", m2.dev, m2.time - b.time));
        }
        if m2.params != b.params && !sets_params {
            return fail(format!(
                "rule 21: the parameters of market {id} changed in {action:?}"
            ));
        }
    }
    // THE RATE OF A DEBT ROW AND ITS BOUNDS ("Interest and the rate, at the
    // market's clock step"). No state says where a rate must stand
    // (`setParams` may move a bound past a standing rate); what an action
    // may do to it is this, by the settings in force BEFORE the action: a
    // rate moves in the action's clock step alone, and `setParams` makes
    // that step first, with the old values (C1), so the bounds a step is
    // held to are always the ones the action found:
    // - it moves only in a clock step of its market in which a whole period
    //   of it is counted (the row's `rate_time` moves on);
    // - inside its bounds, it stays inside;
    // - over the ceiling it does not rise, under the floor it does not fall.
    for (key, a) in &after.s2.margin.debts {
        let (Some(b), Some(b2), Some(a2)) = (
            before.s2.margin.debts.get(key),
            before.s2.markets.get(&key.0),
            after.s2.markets.get(&key.0),
        ) else {
            continue;
        };
        if a.rate == b.rate {
            continue;
        }
        let p = &b2.params.pos;
        let (floor, ceiling) = (
            crate::margin::per_year(p.rate_floor_ppm),
            crate::margin::per_year(p.rate_ceiling_ppm),
        );
        let moved = format!(
            "MG7: the rate of market {}'s debt in token {} went from {} to {} (its bounds: {floor} to {ceiling})",
            key.0, key.1, b.rate, a.rate
        );
        let why = if a2.time == b2.time {
            "the action made no clock step of the market"
        } else if a.rate_time == b.rate_time {
            "no period of it passed in the action"
        } else if (floor..=ceiling).contains(&b.rate) && !(floor..=ceiling).contains(&a.rate) {
            "it was inside its bounds and left them"
        } else if b.rate > ceiling && a.rate > b.rate {
            "it rose while over its ceiling"
        } else if b.rate < floor && a.rate < b.rate {
            "it fell while under its floor"
        } else {
            continue;
        };
        return fail(format!("{moved}: {why}, in {action:?}"));
    }
    // Rules 20, 21: only `ex`, only by these two actions; BAND and QUEUE are
    // never cleared.
    if (sets_open || sets_params) && sender != crate::EX {
        return fail(format!(
            "rule {}: {action:?} was accepted from {sender}",
            if sets_open { 20 } else { 21 }
        ));
    }
    if (after.s2.open, after.s2.built) != (before.s2.open, before.s2.built) && !sets_open {
        return fail(format!("rule 20: the open parts changed in {action:?}"));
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
            if !stage1_exit && left > most {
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
        // (A forced cover's transfers are not the action's own.)
        let cover = crate::cover::transfer::COVER.0;
        if out.transfers.iter().filter(|t| t.data.w != cover).count() > most {
            return fail(format!(
                "I13: {action:?} sent {} transfers ({}); at most {most}",
                out.transfers.len(),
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
        let Some(m2) = after.s2.markets.get(&leg.market) else {
            continue;
        };
        let ((x0, y0), (x1, y1)) = (leg.before, leg.after);
        let speed = m2.params.speed_ppm as u64;
        if !after.s2.is_open(bit::BAND) || speed == 0 {
            continue;
        }
        // The limit as the leg read it: from the product the pool was priced from when
        // the leg was made (a slice of the exit queue in the action's clock step sets it
        // again before any leg) and the average that clock step left.
        let [sb, sq] = clock::stops(leg.k, m2.slow, speed as u32);
        let beyond = if leg.buy { y1 > sq } else { x1 > sb };
        if beyond {
            return fail(format!("I14: a pool leg of market {} ended at ({x1}, {y1}) from ({x0}, {y0}), beyond the limit of {speed} ppm: the base reserve stops at {sb}, the quote reserve at {sq}", leg.market));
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
        // What the slices took out of the fee pots, and what generations that went left to them.
        let (mut pot_out, mut dust) = ([0u64; 2], [0u64; 2]);
        // What the slices took out of the surcharge pots.
        let mut surcharge_out = [0u64; 2];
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
            let live: Vec<(u32, u64)> = gens
                .iter()
                .filter(|(_, gen)| gen.qr > 0)
                .map(|(g, gen)| (*g, gen.qr))
                .collect();
            let waiting: u128 = live.iter().map(|(_, qr)| *qr as u128).sum();
            let (x, fx, y, fy, t) = first.pool;
            let pots = first.surcharge;
            if !first.net && pots != [before.markets[id].sx, before.markets[id].sy] {
                return fail(format!("18s: market {id}: the slice of the clock step was not taken from the surcharge pot as the block found it"));
            }
            // (Margin, part 3: or as the clock step's own covers left it: the pool after one
            // of their purchases, the fee pots with no more than their fees and charges.)
            let b = &before.markets[id];
            let covered = out
                .more
                .cover_legs
                .iter()
                .any(|leg| leg.market == *id && leg.after == (x, y));
            let fees = if out.more.cover_market == *id {
                out.more.cover_pots
            } else {
                [0, 0]
            };
            let found = ((x, y) == (b.x, b.y) || covered)
                && (b.fx..=b.fx + fees[0]).contains(&fx)
                && (b.fy..=b.fy + fees[1]).contains(&fy)
                && t == b.t;
            if !first.net && !found {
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
                            // Every share a slice retires is paid for at the pool's figures,
                            // the surcharge pot's part with the fee pot's.
                            let pay = part(r, leg.shares, t) as u128
                                + part(f, leg.shares, t) as u128
                                + part(pots[tk], leg.shares, t) as u128;
                            surcharge_out[tk] += part(pots[tk], leg.shares, t);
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
        // I12, THE FEE POT IN A LEAVER'S STEP: nothing a slice put aside reaches the fee pot
        // but that rounding: pot after + what the slices took of it = pot before + the dust
        // of generations that went.
        if leavers && before.s2.is_open(bit::QUEUE) {
            let (b, a) = (&before.markets[id], &after.markets[id]);
            for (t, (was, is)) in [(b.fx, a.fx), (b.fy, a.fy)].into_iter().enumerate() {
                // (Part 3: and a forced cover's fee and charge.)
                let was = if out.more.cover_market == *id {
                    was + out.more.cover_pots[t]
                } else {
                    was
                };
                if is as u128 + pot_out[t] as u128 != was as u128 + dust[t] as u128 {
                    return fail(format!("I12: market {id} token {t}: the fee pot went from {was} to {is} in {action:?}; the slices took {} and the generations that went leave {}", pot_out[t], dust[t]));
                }
            }
        }
        // The same of the surcharge pot, to which no dust goes.
        if leavers && before.s2.is_open(bit::QUEUE) {
            let (b, a) = (&before.markets[id], &after.markets[id]);
            for (t, (was, is)) in [(b.sx, a.sx), (b.sy, a.sy)].into_iter().enumerate() {
                if is as u128 + surcharge_out[t] as u128 != was as u128 {
                    return fail(format!("I12: market {id} token {t}: the surcharge pot went from {was} to {is} in {action:?}; the slices took {}", surcharge_out[t]));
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
            if a2.queue.live().len() as u32 > b2.params.exit_generations_max {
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
