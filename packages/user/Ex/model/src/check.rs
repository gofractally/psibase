//! The invariants of actions.md section 2 (I1 to I6, S1) and those the
//! work package adds: conservation per token, share value never falling,
//! no spot row debited outside its owner's action. A driver calls
//! `check_invariants` after every step.

use crate::fault::{Fault, Faults};
use crate::ledger::{kind, Address, EX};
use crate::math::*;
use crate::model::{Action, Answer, Event, Model, Outcome};
use crate::wide::w;
use std::collections::BTreeSet;

fn fail<T>(text: String) -> Result<T, String> {
    Err(text)
}

/// What must hold of any state.
pub fn check_state(m: &Model) -> Result<(), String> {
    let l = &m.ledger;
    for (id, mk) in &m.markets {
        // I1, and what stage 2 makes of it (I1': plus what slices put aside
        // for leavers).
        let more = crate::check2::pool_more(m, *id);
        if l.balance(&Address::pool(*id), mk.base) as i128
            != mk.x as i128 + mk.fx as i128 + mk.sx as i128 + more[0]
            || l.balance(&Address::pool(*id), mk.quote) as i128
                != mk.y as i128 + mk.fy as i128 + mk.sy as i128 + more[1]
        {
            return fail(format!(
                "I1: market {id}: pool rows differ from reserves plus pot"
            ));
        }
        // I6.
        if mk.x < MIN_RESERVE || mk.y < MIN_RESERVE {
            return fail(format!("I6: market {id}: a reserve is empty"));
        }
        // I3.
        let mut due = [0u128; 2];
        for (key, level) in m.levels.range((*id, 0, 0)..=(*id, 1, u32::MAX)) {
            for g in level.gens.values() {
                due[if key.1 == BID { 0 } else { 1 }] += g.due as u128;
            }
        }
        for (i, token) in [mk.base, mk.quote].into_iter().enumerate() {
            // (With what the pool's row still owes the PAID row for a cover's purchases:
            // `Book::paid_due`, 0 unless the pool's row was short of what the covered had
            // not handed over.)
            let row = l.balance(&Address::paid(*id), token) + m.s2.margin.paid_due(*id, token);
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
    // COLLECTED, NOT DONE (the owner, 25 Dec): an action at the most it may collect is
    // accepted as a collection only. Nothing of what was asked is there to be checked.
    let collected = match out.result {
        Answer::Collected(n) => Some(n),
        _ => None,
    };
    if let Some(n) = collected {
        collected_only(before, action, after, out, n)?;
    }
    // Rule 4c is rule 4's entry of the two amounts, and no trade.
    if let (
        None,
        Action::EnterInProportion {
            market,
            token,
            amount,
            at_most,
        },
    ) = (collected, action)
    {
        entered_in_proportion(
            before,
            sender,
            (*market, *token, *amount, *at_most),
            after,
            out,
        )?;
    }
    // Rule 7b's bound on what it reads, and its answer (run 5, 19 Dec).
    if let (None, Action::CancelAll { market }) = (collected, action) {
        cancelled_all(before, sender, *market, after, out)?;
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
        | Action::EnterInProportion { market, .. }
        | Action::ExitPool { market, .. }
        | Action::CancelAll { market }
        | Action::Take { market, .. } => Some(*market),
        // Margin, part 2: a move steps its market's clock (the debt is up
        // to the second before it is read).
        Action::ToMargin { market, .. } | Action::ToSpot { market, .. } => Some(*market),
        Action::PlaceLimit(o) => Some(o.market),
        Action::Cancel { order } | Action::Claim { order } => {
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
        let (t0, t1) = (w(b.t), w(a.t));
        // The pool's size is its kept product: a trade does not change it,
        // an entry and an exit set it again from the reserves.
        if w(a.k).mul(t0).mul(t0) < w(b.k).mul(t1).mul(t1) {
            return fail(format!("share value: market {id}: sqrt(k) per share fell"));
        }
        if w(a.fx).mul(t0) < w(b.fx).mul(t1) || w(a.fy).mul(t0) < w(b.fy).mul(t1) {
            return fail(format!("share value: market {id}: the pot per share fell"));
        }
        if w(a.sx).mul(t0) < w(b.sx).mul(t1) || w(a.sy).mul(t0) < w(b.sy).mul(t1) {
            return fail(format!(
                "share value: market {id}: the surcharge pot per share fell"
            ));
        }
        // Stage 2 (4n): an entry that buys leavers out mints as many shares as its
        // slice retires. It is an entry and an exit: both set the product again.
        let bought_out = out.more.slices.iter().any(|s| s.market == *id && s.net);
        if a.t == b.t && a.k != b.k && !bought_out {
            return fail(format!(
                "I6: market {id}: the kept product moved in a trade"
            ));
        }
        if w(a.x).mul(w(a.y)) < w(a.k) {
            return fail(format!("I6: market {id}: X*Y is under the kept product"));
        }
    }
    crate::check2::check_step(before, sender, action, after, out, named)?;
    // The tape: the numbers of the action's rows, and the rings.
    crate::tape::check_step(before, after, out)
}

/// THE FIRST HALF OF AN ENTRY IN PROPORTION under stage 2 (rule 4c): the
/// action's clock step, made by `rules` from the state before the action, at
/// the action's time. An ACCEPTED entry whose first half those rules refuse
/// fails the check LOUDLY, by its own words. No play reaches that branch: the
/// engine's own first half IS these rules, so an entry the engine accepted
/// had a first half they accept. A build that bends its clock step reaches it
/// on a state made by hand where the rules refuse it (tests/hand2.rs: the
/// queue's count of retired shares at the end of a u64, `overflow`), so it
/// is not a quiet way to "accepted".
/// PLANTED IN THIS CHECK (CheckEntryRefusedQuiet): it is: `None`, and the
/// caller passes the step.
fn first_half(
    rule: &str,
    before: &Model,
    rules: &Model,
    time: u32,
    sender: &str,
    action: &Action,
    market: u32,
) -> Result<Option<(Model, Outcome)>, String> {
    match rules.step_by(time, sender, |run| run.replay_entry(action, market, None)) {
        Ok(done) => Ok(Some(done)),
        Err(_) if before.faults.has(Fault::CheckEntryRefusedQuiet) => Ok(None),
        Err(text) => fail(format!(
            "{rule}: accepted where its clock step is refused `{text}` (no play reaches this; a state made by hand does)"
        )),
    }
}

/// The time of an accepted entry: the clock's after it (stage 2), which is
/// the time of the entry's own `poolChanged`.
fn entry_time(market: u32, after: &Model, out: &Outcome) -> u32 {
    let said = out.events.iter().find_map(|e| match e {
        Event::PoolChanged { time, .. } => Some(*time),
        _ => None,
    });
    after
        .s2
        .markets
        .get(&market)
        .map(|m2| m2.time)
        .or(said)
        .unwrap_or(0)
}

/// Rule 7b (run 5, the coordinator's decision of 19 Dec): `cancelAll` EXAMINES the first
/// `CANCEL_ALL_EXAMINED` of the sender's orders of the market, in the order of their ids,
/// cancels at most `CANCEL_ALL_MAX` of them, and its answer says how many and whether an
/// order of the sender's lies beyond the last one it judged. Held by the rows alone: the
/// orders that are gone are among the first 64 the sender had, as many as the answer says,
/// and `more` is what the sender's orders as the action found them make it (where the 32
/// were reached: an order after the last one cancelled; else: a 65th).
fn cancelled_all(
    before: &Model,
    sender: &str,
    market: u32,
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    let Answer::CancelAll(said) = out.result else {
        return fail(format!(
            "7b: cancelAll answers {:?}, not how many it cancelled and whether more remain",
            out.result
        ));
    };
    let mine: Vec<u64> = before
        .orders
        .iter()
        .filter(|(_, o)| o.market == market && o.owner == sender)
        .map(|(id, _)| *id)
        .collect();
    let gone: Vec<usize> = (0..mine.len())
        .filter(|i| !after.orders.contains_key(&mine[*i]))
        .collect();
    if gone.len() != said.cancelled as usize || gone.len() > CANCEL_ALL_MAX {
        return fail(format!(
            "7b: cancelAll says {} cancelled; {} of the sender's orders are gone; at most {CANCEL_ALL_MAX}",
            said.cancelled,
            gone.len()
        ));
    }
    if let Some(i) = gone.iter().find(|i| **i >= CANCEL_ALL_EXAMINED) {
        return fail(format!(
            "7b: cancelAll took order {}, number {} of the sender's in the market: it examines the first {CANCEL_ALL_EXAMINED} and reads no further",
            mine[*i],
            i + 1
        ));
    }
    let judged = match gone.last() {
        Some(last) if gone.len() == CANCEL_ALL_MAX => last + 1,
        _ => mine.len().min(CANCEL_ALL_EXAMINED),
    };
    if said.more != (judged < mine.len()) {
        return fail(format!(
            "7b: cancelAll says more = {}; the sender had {} orders in the market and it judged the first {judged}",
            said.more,
            mine.len()
        ));
    }
    Ok(())
}

/// Rule 4c, of one ACCEPTED `enterInProportion(market, token, amount,
/// at_most)`.
///
/// STAGE 2 (run 5, the coordinator's point 3): the entry is held to rule 4
/// FROM THE STATE ITS OWN CLOCK STEP LEAVES, not from the state before the
/// action: the clock step's slice of the exit queue moves the pool. That
/// state is made here by the rules with no fault planted
/// (`Run::replay_entry`: the clock step), and the action's transfers must
/// begin with that half's (it sends none). With no part of stage 2 open, or
/// in the instant of an earlier clock step, it is the state before the
/// action.
///
/// The other token's amount is worked out here, from the pool's two rows
/// with the fee pot as that state has them and by this function's own
/// arithmetic (a u64 times a u64 is exact in a u128): `ceil(amount * O /
/// G)`. Then: it is not over `at_most`; nothing of the entry is a trade; and
/// the state, the transfers and the events are those of rule 4's `enterPool`
/// with the two amounts, each on its own side, made from that state, and 4n
/// after it.
fn entered_in_proportion(
    before: &Model,
    sender: &str,
    (market, token, amount, at_most): (u32, u32, u64, u64),
    after: &Model,
    out: &Outcome,
) -> Result<(), String> {
    let action = Action::EnterInProportion {
        market,
        token,
        amount,
        at_most,
    };
    let Some(mk) = before.markets.get(&market) else {
        return fail(format!("4c: accepted for market {market}, which is none"));
    };
    let from_base = if token == mk.base {
        true
    } else if token == mk.quote {
        false
    } else {
        return fail(format!(
            "4c: accepted for token {token}, which is not market {market}'s"
        ));
    };
    // The action's time: the clock's after it (stage 2), which is the time of
    // the entry's own `poolChanged`.
    let said = out.events.iter().find_map(|e| match e {
        Event::PoolChanged { time, .. } => Some(*time),
        _ => None,
    });
    let time = entry_time(market, after, out);
    let mut plain = before.clone();
    plain.faults = Faults::NONE;
    // THE FIRST HALF: the clock step. (Refused by the plain rules: the check
    // fails by its own words; `first_half`.)
    let Some((first, firsts)) = first_half("4c", before, &plain, time, sender, &action, market)?
    else {
        return Ok(());
    };
    // The figure: of the rows the first half leaves. PLANTED IN THIS CHECK
    // (CheckEnterFromBefore): of the rows as the action found them.
    let read = if before.faults.has(Fault::CheckEnterFromBefore) {
        before
    } else {
        &first
    };
    let (rx, ry) = read.markets[&market].totals();
    // Margin, part 2: a share's worth counts the interest charged so far.
    let pool = &read.markets[&market];
    let (rx, ry) = (
        rx + read.s2.margin.earned(market, pool.base) as u128,
        ry + read.s2.margin.earned(market, pool.quote) as u128,
    );
    let (g, o) = if from_base { (rx, ry) } else { (ry, rx) };
    if amount == 0 || g == 0 {
        return fail(format!(
            "4c: accepted for {amount} of token {token}, of which the pool holds {g}"
        ));
    }
    let Ok(other) = u64::try_from((amount as u128 * o).div_ceil(g)) else {
        return fail("4c: accepted where the other token's amount does not fit a u64".into());
    };
    if other > at_most {
        return fail(format!(
            "4c: accepted with {other} of the other token, over atMost {at_most}"
        ));
    }
    let Answer::Enter(r) = &out.result else {
        return fail(format!("4c: answered {:?}", out.result));
    };
    // The action's transfers begin with the first half's.
    let sent = firsts.transfers.len();
    if out.transfers.len() < sent || out.transfers[..sent] != firsts.transfers[..] {
        return fail("4c: the action's transfers do not begin with those of its clock step".into());
    }
    // No trade OF THE ENTRY: no leg in the result, nothing on the action's
    // own tape, none of the entry's transfers names one, the block's count
    // of trades and the last price as the first half left them.
    if r.sold != Pair::default()
        || r.bought != Pair::default()
        || r.fee != 0
        || r.levels != 0
        || out.events.iter().any(|e| matches!(e, Event::Traded { .. }))
        || out.transfers[sent..].iter().any(|t| t.data.t.is_some())
        || after.trades_in_block != first.trades_in_block
        || after.markets.get(&market).map(|m| m.last) != Some(first.markets[&market].last)
    {
        return fail(format!(
            "4c: a trade: sold {:?}, bought {:?}, fee {}, levels {}",
            r.sold, r.bought, r.fee, r.levels
        ));
    }
    // An entry changes the pool's row and says so. Under stage 2 an entry
    // whose shares all net against the exit queue (4n) leaves the row as it
    // was and says no `poolChanged`; every other event is held by the
    // comparison with the plain rules' below.
    let row = |m: &Model| m.markets.get(&market).map(|p| (p.x, p.y, p.t, p.fx, p.fy));
    if said.is_none() && row(before) != row(after) {
        return fail("4c: an entry that did not say the pool's figures".into());
    }
    // Rule 4's entry of exactly the two, from the state the first half
    // leaves: both halves again, as one action.
    let (base, quote) = if from_base {
        (amount, other)
    } else {
        (other, amount)
    };
    let (mut want, by_rule_4) = match plain.step_by(time, sender, |run| {
        run.replay_entry(&action, market, Some((base, quote)))
    }) {
        Ok(done) => done,
        Err(text) => {
            return fail(format!(
                "4c: accepted where enterPool({base}, {quote}) is refused `{text}`"
            ))
        }
    };
    want.faults = after.faults;
    if want != *after {
        return fail(format!(
            "4c: the state is not the one enterPool({base}, {quote}) leaves"
        ));
    }
    if by_rule_4.transfers != out.transfers || by_rule_4.events != out.events {
        return fail(format!(
            "4c: the transfers or the events are not those of enterPool({base}, {quote})"
        ));
    }
    if by_rule_4.more != out.more {
        return fail(format!(
            "4c: what stage 2 says of the action (its slices, its events 8 and up) is not what its clock step and enterPool({base}, {quote}) make"
        ));
    }
    let Answer::Enter(e) = &by_rule_4.result else {
        return fail("4c: enterPool has no result".into());
    };
    // The answer: rule 4's shares and what it took; nothing was taken beyond
    // that, so nothing is returned.
    if (r.shares, r.paid_in) != (e.shares, e.paid_in) || r.returned != Pair::default() {
        return fail(format!(
            "4c: answered {} shares, paid in {:?}, returned {:?}; enterPool({base}, {quote}) mints {} for {:?}",
            r.shares, r.paid_in, r.returned, e.shares, e.paid_in
        ));
    }
    Ok(())
}

/// COLLECTED, NOT DONE (the owner, 25 Dec; `Run::at_the_limit`): what must hold of an
/// action accepted AS A COLLECTION ONLY, whatever was asked. It says for how many
/// positions it handed over, AT LEAST ONE (a collection of nothing is a refusal). Every
/// transfer of it is a cover's own (a hand-over, and what the pool's row then pays the
/// row the orders are paid from): nothing left or reached a row for what was asked. No
/// order was made or removed, and every market's parameters are as they were.
fn collected_only(
    before: &Model,
    action: &Action,
    after: &Model,
    out: &Outcome,
    n: u32,
) -> Result<(), String> {
    let handed = out.more.handed.len();
    if n == 0 || n as usize != handed {
        return fail(format!(
            "collected: answered {n} and handed over for {handed} ({action:?})"
        ));
    }
    let cover = crate::cover::transfer::COVER.0;
    if let Some(t) = out.transfers.iter().find(|t| t.data.w != cover) {
        return fail(format!(
            "collected: a transfer of the action's own: {} of {} from {} to {}",
            t.data.w, t.amount, t.from, t.to
        ));
    }
    if !before.orders.keys().eq(after.orders.keys()) || before.next_order != after.next_order {
        return fail("collected: an order was made or removed".into());
    }
    let same = |(id, b): (&u32, &crate::stage2::Market2)| {
        after.s2.markets.get(id).map(|a| a.params) == Some(b.params)
    };
    if !before.s2.markets.iter().all(same) {
        return fail("collected: a market's parameters changed".into());
    }
    Ok(())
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
