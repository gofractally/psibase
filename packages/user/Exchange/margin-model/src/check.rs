//! What must hold. `invariants` recomputes everything from the parts and
//! trusts none of the model's own totals. `apply_checked` wraps one action
//! with the checks that compare before and after.
use crate::model::*;
use crate::params::*;
use crate::wide::*;

fn fp(a: u64) -> u128 {
    (a as u128) << FP
}

/// The state invariants. Err names the property and says what was found.
pub fn invariants(m: &Market) -> Result<(), String> {
    for t in 0..2 {
        // No negative balance; conservation to the atom.
        if m.cash[t] < 0 {
            return Err(format!("cash-not-negative: the contract holds {} {}", m.cash[t], tok(t)));
        }
        let wallets: u128 = m.wallet.iter().map(|w| w[t] as u128).sum();
        let fuel = if t == QUOTE { m.fuel_sink as u128 } else { 0 };
        if wallets + m.cash[t] as u128 + fuel != m.supply[t] as u128 {
            return Err(format!("conservation: {} wallets {} + contract {} + fuel paid {} != supply {}", tok(t), wallets, m.cash[t], fuel, m.supply[t]));
        }
        // The balance sheet: what the contract holds plus what it is owed
        // equals every claim on it, each in a named account.
        let orders: u64 = m.book[t].values().map(|l| l.out).sum();
        let locked: u64 = m.debt[1 - t].levels.values().map(|l| l.locked).sum();
        let claims: u128 = m.claims.iter().map(|c| c[t]).sum();
        let assets = ((m.cash[t] as u128) << FP) + m.debt[t].sd + m.loss[t];
        let owed = fp(m.res[t]) + fp(orders) + fp(locked) + claims + m.equity_interest[t] + m.residual[t] + m.fill_dust[t] + m.surplus_dust[t] + m.fees[t] + m.surcharge[t] + fp(m.rq.held[t]) + m.penalty[t];
        if assets != owed {
            return Err(format!("balance-sheet: {} assets {} != claims {}", tok(t), assets, owed));
        }
        // The relay's own holding never goes negative: y_a = y - (SD - D_ext).
        if fp(m.res[t]) + m.debt[t].sd.min(fp(orders)) < m.debt[t].sd {
            return Err(format!("relay-holding: {} reserve less than what the relay has lent", tok(t)));
        }
        // Interest charged = credited to the band + relay equity + residual.
        let d = &m.debt[t];
        if d.cum_charged != d.cum_band + d.cum_equity + d.cum_residual {
            return Err(format!("interest-split: {} charged {} != {} + {} + {}", tok(t), d.cum_charged, d.cum_band, d.cum_equity, d.cum_residual));
        }
        if claims + (m.claims_paid[t] << FP) != d.cum_band {
            return Err(format!("interest-claims: {} unpaid {} + paid {} != credited {}", tok(t), claims, m.claims_paid[t], d.cum_band));
        }
        if d.rate < m.p.rate_floor || d.rate > m.rate_cap() {
            return Err(format!("rate-bounds: {} rate {}", tok(t), d.rate));
        }
        // Positions add up to their levels and the levels to the pool.
        let mut units = 0u128;
        for (j, lvl) in &d.levels {
            let mut u = 0u128;
            let mut c = 0u64;
            for a in &lvl.members {
                match d.pos[*a] {
                    Some(p) if p.level == *j => {
                        u += p.units;
                        c += m.locked_at(t, p.units, *j);
                    }
                    _ => return Err(format!("levels: member {a} of level {j} has no such position")),
                }
            }
            if u != lvl.units || c != lvl.locked || u == 0 {
                return Err(format!("levels: level {j} units or collateral do not add up"));
            }
            units += u;
        }
        if units != d.shares || d.pos.iter().flatten().map(|p| p.units).sum::<u128>() != d.shares {
            return Err(format!("levels: {} units {} != pool shares {}", tok(t), units, d.shares));
        }
        if (d.shares == 0) != (d.sd == 0) {
            return Err(format!("pool: {} debt {} with {} shares", tok(t), d.sd, d.shares));
        }
        if m.book[t].len() > m.p.max_price_levels {
            return Err("caps: price levels".into());
        }
        for (tick, l) in &m.book[t] {
            if l.out == 0 || l.makers.values().sum::<u128>() != l.shares || l.makers.values().any(|s| *s == 0) || l.lend.iter().any(|a| !l.makers.contains_key(a)) {
                return Err(format!("book: level {tick} holding {}", tok(t)));
            }
        }
    }
    if m.tf != [0, 0] {
        return Err("fee-scratch: a trade's fee was left unsettled".into());
    }
    if (m.res[0] as u128) * (m.res[1] as u128) < m.k {
        return Err("curve: x*y < K".into());
    }
    let pending: u64 = m.pending.values().flat_map(|h| h.values()).sum();
    if m.eq.iter().sum::<u64>() + pending + m.rq.shares + m.eq_locked != m.eq_total {
        return Err("equity: shares do not add up".into());
    }
    // The pending pool: the accounts' units stand for no more shares than
    // it holds and for no more proceeds than are held for it.
    let (mut shares, mut due) = (0u128, [0u128; 2]);
    for a in 0..m.eq.len() {
        let (u, d) = m.rq_view(a);
        if u > 0 {
            shares += muldiv(u, m.rq.shares as u128, m.rq.units);
        }
        due[0] += d[0] as u128;
        due[1] += d[1] as u128;
    }
    if shares > m.rq.shares as u128 || due[0] > m.rq.held[0] as u128 || due[1] > m.rq.held[1] as u128 || (!m.p.redeem_fifo && (m.rq.shares > 0) != (m.rq.units > 0)) || (m.p.redeem_fifo && m.rq.fifo.iter().map(|e| e.1).sum::<u64>() != m.rq.shares) {
        return Err(format!("pending-pool: units stand for {shares} shares and {due:?} of proceeds; the pool holds {} shares and {:?}", m.rq.shares, m.rq.held));
    }
    maintenance(m)
}

/// No position is below the maintenance bound. Written apart from the
/// model's own test: ratio and reserve are rebuilt here from the parts.
pub fn maintenance(m: &Market) -> Result<(), String> {
    if m.r4() {
        // Rules r4: no level's line is past the edge.
        for d in 0..2 {
            if let Some(j) = m.failing_levels(d, false).first() {
                return Err(format!("maintenance: {} debt level {j} is past the edge after the action", tok(d)));
            }
        }
        return Ok(());
    }
    for d in 0..2 {
        let db = &m.debt[d];
        let Some(worst) = db.levels.keys().next() else { continue };
        let debt = ceil_atoms(db.sd) as i128;
        for (j, lvl) in &db.levels {
            // Band: the orders holding the debt token at a price the worst ratio can pay.
            let mut band = 0i128;
            for (t, o) in &m.book[d] {
                let asked_num; // what the order asks, collateral per debt, as num/den
                let asked_den;
                if d == QUOTE {
                    asked_num = PRICE_ONE;
                    asked_den = m.price(*t);
                } else {
                    asked_num = m.price(*t);
                    asked_den = PRICE_ONE;
                }
                let inside = match m.p.band_edge {
                    // worst ratio = shares * price(worst) / (sd * 2^32)
                    BandEdge::RMin => mul((asked_num * m.fee_factor()) << FP, db.sd) <= mul(db.shares * m.price(*worst), asked_den * PPM),
                    BandEdge::RelayCover => {
                        let z = m.res[d] as i128 - debt;
                        z <= 0 || mul(asked_num, (z * z) as u128) <= mul(m.k, asked_den)
                    }
                };
                if inside {
                    let own: u64 = o.makers.iter().filter(|(a, _)| lvl.members.contains(a)).map(|(_, s)| o.size_of(*s)).sum();
                    band += (o.out - own) as i128;
                }
            }
            let z = m.res[d] as i128 + band - debt;
            let ok = z > 0 && mul(db.shares * m.price(*j), (z * z) as u128 * PPM) >= mul(m.k * m.fee_factor(), db.sd << FP);
            if !ok {
                return Err(format!("maintenance: {} debt level {j} is below the bound after the action", tok(d)));
            }
        }
    }
    Ok(())
}

/// What one checked action found.
#[derive(Default, Debug)]
pub struct Found {
    pub refused: Option<&'static str>,
    /// A rule of the model itself that did not hold (a refusal that changed
    /// something, an admission below creation, a batch at two prices, a
    /// position left below maintenance) or S1. The run stops here.
    pub hard: Option<String>,
    /// Solvency violations S2..S4 and design claims that did not hold:
    /// (name, detail). The name starts with S2, S3 or S4 for solvency.
    pub soft: Vec<(&'static str, String)>,
}

/// How much checking one action gets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// S1 and the model's own rules only (used inside the simulations).
    Plain,
    /// S1 to S4 in full: the simulations too.
    Solvency,
    /// And the design-claim comparisons.
    Claims,
}

fn same_but_search(a: &Market, b: &Market) -> bool {
    let mut b2 = b.clone();
    b2.p.plan_search = a.p.plan_search;
    b2.p.side_rule = a.p.side_rule;
    *a == b2
}

/// S2: a simulated liquidation of ALL positions from this state, as one
/// batch (crossed where both sides owe), repays every unit of debt and no
/// level's collateral runs out. Returns the state after it.
pub fn s2_liquidate_all(m: &Market) -> (Market, Option<String>) {
    let mut all = m.clone();
    all.force_cover_all();
    let mut bad = None;
    for e in &all.events {
        if let Event::Batch(b) = e {
            let short: u64 = b.levels.iter().map(|l| l.shortfall).sum();
            if short > b.dust_allowance || b.written_off > 0 {
                bad = Some(format!("liquidating every position at once: {} debt, {} of collateral short, {} of debt the market could not supply", tok(b.side), short, b.written_off));
            }
        }
    }
    if all.debt[0].sd != 0 || all.debt[1].sd != 0 {
        bad = Some("liquidating every position at once left debt".into());
    }
    (all, bad)
}

/// The owner's form of S3 (note section 0a): a cancel goes through only if
/// the maker can pay the displacement it causes. Such a refusal is the
/// rule at work, not a violation; it is counted under its own name.
fn s3_name(why: &'static str, violation: &'static str) -> &'static str {
    if why == "displacer cannot pay for the covers its action causes" {
        "cancel-refused-maker-cannot-pay-displacement"
    } else {
        violation
    }
}

/// S3: every resting order can leave in full now, each one alone and all
/// of them one after another: in cash, or filled at its own price by the
/// cover its leaving causes, provided its maker can pay the displacement.
pub fn s3_orders_leave(m: &Market) -> Vec<(&'static str, String)> {
    let mut out = vec![];
    let orders: Vec<(usize, i32, Acct)> = (0..2).flat_map(|h| m.book[h].iter().flat_map(move |(t, l)| l.makers.keys().map(move |a| (h, *t, *a)))).collect();
    for (h, tick, acct) in &orders {
        let mut c = m.clone();
        let act = Action::Cancel { acct: *acct, hold: *h, tick: *tick };
        let g = apply_checked(&mut c, &act, Depth::Plain);
        if let Some(e) = g.hard {
            out.push(("S3-order-alone", format!("{act}: {e}")));
        } else if let Some(why) = g.refused {
            out.push((s3_name(why, "S3-order-alone-refused"), format!("{act}: {why}")));
        }
    }
    let mut c = m.clone();
    for (h, tick, acct) in &orders {
        if c.order_size(*acct, *h, *tick).is_none() {
            continue; // a cover caused by an earlier cancel filled it whole
        }
        let act = Action::Cancel { acct: *acct, hold: *h, tick: *tick };
        let g = apply_checked(&mut c, &act, Depth::Plain);
        if let Some(e) = g.hard {
            out.push(("S3-orders-all-at-once", format!("{act}: {e}")));
            break;
        } else if let Some(why) = g.refused {
            out.push((s3_name(why, "S3-orders-all-at-once-refused"), format!("{act}: {why}")));
            break;
        }
    }
    out
}

/// S4 (second half): after covering everything, all relay equity is
/// redeemable: the contract holds the curve's reserves on top of everything
/// it owes to others. Equivalently, the losses carried by relay equity do
/// not exceed its balances outside the curve.
pub fn s4_equity_redeemable(after_cover_all: &Market) -> Option<(&'static str, String)> {
    let m = after_cover_all;
    for t in 0..2 {
        let orders: u64 = m.book[t].values().map(|l| l.out).sum();
        let claims: u128 = m.claims.iter().map(|c| c[t]).sum();
        let others = fp(orders) + claims + fp(m.rq.held[t]);
        let have = (m.cash[t] as u128) << FP;
        if have < others + fp(m.res[t]) {
            // Short by no more than the rounding dust relay equity has carried?
            let name = if others + fp(m.res[t]) - have <= m.dust_lost[t] { "S4-short-by-rounding-dust-only" } else { "S4-equity-not-redeemable" };
            return Some((name, format!("after covering everything the contract holds {} {} but owes {} to others and {} to the curve; losses carried {}, of which rounding dust {}", m.cash[t], tok(t), others >> FP, m.res[t], m.loss[t] >> FP, m.dust_lost[t] >> FP)));
        }
    }
    None
}

/// S4 restated for the daily rule (note section 16): after covering
/// everything, ALL relay equity is redeemable EVENTUALLY: every holder asks
/// for everything, a moment runs each day, and the pool is paid out to the
/// permanent lock in a bounded number of days with S1 holding at every
/// step (nothing negative, the balance sheet exact) and every unit's
/// proceeds claimable. Returns the days it took.
pub fn s4_drain(after_cover_all: &Market) -> Result<u64, (&'static str, String)> {
    let mut m = after_cover_all.clone();
    if m.p.redeem_rule == RedeemRule::Notice24h {
        return Ok(0);
    }
    // Continuous: the drain is simulated a day at a time, so a block may pay a day's worth here.
    m.p.redeem_gap_cap = m.p.redeem_day;
    m.p.redeem_slice = 1;
    let n = m.eq.len();
    for a in 0..n {
        if m.eq[a] > 0 && m.apply(&Action::RequestRedeem { acct: a, shares: m.eq[a] }).is_err() {
            return Err(("S4-drain-request-refused", format!("account {a} could not ask for its shares")));
        }
    }
    // (1 - 5%)^days * shares <= 1 gives the bound; the day's limit is never less than one share.
    let bound = 40 + (m.eq_total as f64).ln() as u64 * 1_000_000 / m.p.redeem_limit_ppm.max(1) * 11 / 10;
    let mut days = 0;
    while m.rq_pending_total() > 0 {
        if days > bound {
            return Err(("S4-drain-not-finished", format!("{} shares still pending after {days} daily moments", m.rq_pending_total())));
        }
        m.apply(&Action::NewBlock { dt: m.p.redeem_day }).unwrap();
        if !(0..n).any(|a| m.apply(&Action::Poke { acct: a }).is_ok()) {
            return Err(("S4-drain-step-refused", "no account could send the day's first action".into()));
        }
        if let Err(e) = invariants(&m) {
            return Err(("S4-drain-S1", format!("day {days} of paying everything out: {e}")));
        }
        days += 1;
    }
    for a in 0..n {
        let _ = m.apply(&Action::ClaimRedeemed { acct: a });
    }
    if let Err(e) = invariants(&m) {
        return Err(("S4-drain-S1", format!("after the last claim: {e}")));
    }
    if m.eq_total != m.eq_locked || m.eq.iter().any(|e| *e > 0) {
        return Err(("S4-drain-shares-left", format!("{} shares exist, {} are the lock", m.eq_total, m.eq_locked)));
    }
    if let Some(e) = s4_equity_redeemable(&m) {
        // Short by no more than the rounding dust relay equity carries: the same finding as before the drain.
        return Err((if e.0 == "S4-short-by-rounding-dust-only" { e.0 } else { "S4-drain-short" }, e.1));
    }
    Ok(days)
}

/// Apply one action with the checks its depth asks for.
pub fn apply_checked(m: &mut Market, a: &Action, depth: Depth) -> Found {
    let mut f = Found::default();
    let before = m.clone();
    let r = m.apply(a);
    if let Err(Refusal(why)) = r {
        f.refused = Some(why);
        let mut cmp = m.clone();
        cmp.events = before.events.clone();
        if cmp != before {
            f.hard = Some(format!("refusal-changes-nothing: refused ({why}) but the state changed"));
        }
        return f;
    }
    if let Err(e) = invariants(m) {
        f.hard = Some(e);
        return f;
    }
    // Admission: a borrow or a withdrawal leaves the account at or above creation.
    match *a {
        Action::Borrow { acct, debt, .. } => {
            let p = m.debt[debt].pos[acct].expect("a borrower has a position");
            if !m.creation_ok(debt, p.level) {
                f.hard = Some("creation: a borrow was admitted below the creation bound".into());
            }
        }
        Action::SetLevel { acct, debt, level } => {
            let was = before.debt[debt].pos[acct].map(|p| p.level);
            if was.map_or(false, |w| if m.r4() { m.ratio_of(debt, level) < before.ratio_of(debt, w) } else { level < w }) && !m.creation_ok(debt, level) {
                f.hard = Some("creation: a withdrawal was admitted below the creation bound".into());
            }
        }
        _ => {}
    }
    let mut batch = false;
    let mut displaced_paid = [0u64; 2];
    for e in &m.events {
        match e {
            Event::Batch(b) => {
                batch = true;
                let c = 1 - b.side;
                let sum: u64 = b.levels.iter().map(|l| l.charge).sum();
                let whole = b.levels.iter().all(|l| l.collateral + l.shortfall == l.charge + l.surplus + l.penalty);
                if sum != b.charged || !whole || b.charged + b.displacer_paid < b.sold {
                    f.hard = Some("batch: the charges do not add up to what was sold".into());
                }
                if b.displacer.is_none() {
                    // One price: every level pays the same per unit of debt, to the rounding.
                    let total: u128 = b.levels.iter().map(|l| l.debt as u128).sum();
                    for l in &b.levels {
                        if l.charge != muldiv_ceil(l.debt as u128, b.sold as u128, total) as u64 {
                            f.hard = Some("batch: levels were charged different prices".into());
                        }
                    }
                }
                displaced_paid[c] += b.displacer_paid;
                // S2 as it really happened: a level's collateral ran out, or
                // debt was written off. Named by what caused the batch.
                let short: u64 = b.levels.iter().map(|l| l.shortfall).sum();
                // Stated dust: what integer rounding alone can leave a batch
                // short (Batch::dust_allowance says how it is reckoned).
                if b.written_off == 0 && short > 0 && short <= b.dust_allowance {
                    f.soft.push(("dust-shortfall", format!("{short} atom(s) short on a {} cover of {} {} (allowance {})", b.cause, b.bought, tok(b.side), b.dust_allowance)));
                } else if short > 0 || b.written_off > 0 {
                    let name = match b.cause {
                        "time" => "S2-loss-in-time-step-batch",
                        "interest" => "S2-loss-at-virtual-time-liquidation",
                        "redemption" => "S2-loss-at-redemption",
                        "trade" => "S2-loss-in-trade-batch",
                        "cascade" => "S2-loss-in-cascade",
                        _ => "S2-loss-in-displacement",
                    };
                    f.soft.push((name, format!("{} batch on {} debt {}: sold {}, collateral short {}, debt written off {}", b.cause, tok(b.side), b.bought + b.written_off, b.sold, short, b.written_off)));
                }
            }
            Event::Redeemed { fallback: true, .. } => {
                f.soft.push(("redemption-opening-reserves-unpayable", "the reserves after the covers could not pay a share of the opening reserves".into()));
            }
            Event::Cancelled { acct, hold, tick, size, refund } => {
                // A cancel pays in full at once: in cash, or where the cover
                // it caused filled it, in the other token at its own price.
                let filled = size - refund;
                if m.r4() && filled > 0 {
                    f.hard = Some("cancel: under rules r4 a cancel returns the whole order or is refused".into());
                }
                if filled > 0 && !batch {
                    f.hard = Some("cancel: paid less than the order without a cover having filled it".into());
                }
                let o = 1 - hold;
                let got = (m.wallet[*acct][o] + displaced_paid[o]) as i128 - before.wallet[*acct][o] as i128;
                // Due at the order's own price, to one atom of the order's
                // own token and one of the proceeds (a shared level's rounding).
                let due = if filled > 1 { m.lvl_in(*hold, *tick, filled - 1) as i128 - 2 } else { 0 };
                if got < due {
                    f.hard = Some(format!("cancel: {filled} was filled by the cover but only {got} came for it, {due} due"));
                }
            }
            _ => {}
        }
    }
    // Between a new block and its first action the time step is still
    // owed; the simulations are made on states that have done it.
    if f.hard.is_some() || depth == Depth::Plain || m.step_due {
        return f;
    }
    if m.r4() {
        r4_checks(m, &mut f);
        return f;
    }
    // ---- S2, S3, S4: the simulations, after every action ----
    let (covered, bad) = s2_liquidate_all(m);
    if let Some(e) = bad {
        f.soft.push(("S2-liquidate-all", e));
    }
    if let Some(e) = s4_equity_redeemable(&covered) {
        f.soft.push(e);
    }
    f.soft.extend(s3_orders_leave(m));
    // The drain is long: at every action of the deep checks, else on about one state in 24.
    if depth == Depth::Claims || m.state_key() % 24 == 0 {
        if let Err(e) = s4_drain(&covered) {
            f.soft.push(e);
        }
    }
    if depth != Depth::Claims {
        return f;
    }
    // One level at a time: does the result depend on the order of visiting,
    // and does it differ from taking every failing level at once?
    {
        let mut alt = before.clone();
        alt.p.plan_search = PlanSearch::WorstFirst;
        let mut alt2 = before.clone();
        alt2.p.plan_search = PlanSearch::BestFirst;
        let (ok, ok2) = (alt.apply(a).is_ok(), alt2.apply(a).is_ok());
        if ok != ok2 || !same_but_search(&alt, &alt2) {
            f.soft.push(("one-at-a-time-depends-on-visiting-order", "adding one level at a time, worst-first and best-first give different results".into()));
        }
        if !ok || !same_but_search(m, &alt) {
            f.soft.push(("all-at-once-differs-from-one-at-a-time", "taking every failing level at once covers levels that one at a time would spare".into()));
        }
    }
    // Cancelling every order in the band at once covers no position that
    // is at or above the creation bound.
    for d in 0..2 {
        let safe: Vec<i32> = m.debt[d].levels.keys().copied().filter(|j| m.creation_ok(d, *j)).collect();
        if safe.is_empty() {
            continue;
        }
        let mut c = m.clone();
        loop {
            let next = c.book[d].iter().find(|(t, _)| c.in_band(d, **t)).map(|(t, l)| (*t, *l.makers.keys().next().unwrap()));
            let Some((tick, acct)) = next else { break };
            let before_levels: Vec<i32> = c.debt[d].levels.keys().copied().collect();
            if c.apply(&Action::Cancel { acct, hold: d, tick }).is_err() {
                break;
            }
            for e in &c.events {
                if let Event::Batch(b) = e {
                    if b.side == d && b.levels.iter().any(|l| safe.contains(&l.tick) && before_levels.contains(&l.tick)) {
                        f.soft.push(("band-cancel-covers-a-safe-position", format!("a {} debt level at or above the creation bound was covered", tok(d))));
                    }
                }
            }
        }
    }
    f
}

/// Rules r4, "no default by construction": the committed orders and the
/// relay at the reference price can buy all collateral at prices that
/// repay all debt. The relay is set to the reserves the trigger values it
/// at, every order that is not lendable is taken away, and everything is covered.
pub fn s2_at_average(m: &Market) -> Option<String> {
    let mut c = m.clone();
    c.res = [c.ref_reserve(BASE) + 1, c.ref_reserve(QUOTE) + 1];
    while (c.res[0] as u128) * (c.res[1] as u128) < c.k {
        c.res[0] += 1;
        c.res[1] += 1;
    }
    for h in 0..2 {
        let ticks: Vec<i32> = c.book[h].keys().copied().collect();
        for t in ticks {
            let l = c.book[h].get_mut(&t).unwrap();
            let out = l.lend_size(None);
            let lend = l.lend.clone();
            l.makers.retain(|a, _| lend.contains(a));
            l.shares = l.makers.values().sum();
            l.out = out;
            if l.out == 0 || l.shares == 0 {
                c.book[h].remove(&t);
            }
        }
    }
    c.force_cover_all();
    for e in &c.events {
        if let Event::Batch(b) = e {
            let short: u64 = b.levels.iter().map(|l| l.shortfall).sum();
            if short > b.dust_allowance || b.written_off > 0 {
                return Some(format!("committed orders and the relay at the reference price: {} debt {}, {} of collateral short, {} the market could not supply", tok(b.side), b.bought + b.written_off, short, b.written_off));
            }
        }
    }
    None
}

/// S2 to S4 as rules r4 section 10 restates them.
fn r4_checks(m: &Market, f: &mut Found) {
    let (covered, bad) = s2_liquidate_all(m);
    if let Some(e) = bad {
        f.soft.push(("S2-liquidate-all", e));
    }
    if let Some(e) = s2_at_average(m) {
        f.soft.push(("S2-at-average", e));
    }
    if let Some(e) = s4_equity_redeemable(&covered) {
        f.soft.push(e);
    }
    if m.state_key() % 24 == 0 {
        if let Err(e) = s4_drain(&covered) {
            f.soft.push(e);
        }
    }
    // S3: a cancel is free or refused. An order that is not lendable always leaves.
    for h in 0..2 {
        for (t, l) in &m.book[h] {
            for a in l.makers.keys() {
                let mut c = m.clone();
                let act = Action::Cancel { acct: *a, hold: h, tick: *t };
                let g = apply_checked(&mut c, &act, Depth::Plain);
                if let Some(e) = g.hard {
                    f.soft.push(("S3-cancel", format!("{act}: {e}")));
                } else if let Some(why) = g.refused {
                    if l.lend.contains(a) && why == LOCKED {
                        f.soft.push(("lender-locked", format!("{act}: {why}")));
                    } else {
                        f.soft.push(("S3-cancel-refused", format!("{act}: {why}")));
                    }
                } else if c.wallet[*a][h] != m.wallet[*a][h] + l.size_of(l.makers[a]) || c.wallet[*a][1 - h] != m.wallet[*a][1 - h] {
                    f.soft.push(("S3-cancel-not-whole", format!("{act}: the maker did not get exactly the order back")));
                }
            }
        }
    }
}
