//! Recorded runs for the page. This is the only place where floats appear:
//! integers of the model are turned into numbers for drawing. Nothing here
//! feeds back into the model.
use crate::model::*;
use crate::params::*;
use std::fmt::Write;

fn f(v: f64) -> String {
    if !v.is_finite() {
        return "null".into();
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.into()
    }
}
fn opt(v: Option<f64>) -> String {
    v.map_or("null".into(), f)
}
fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn atoms(fp: u128) -> f64 {
    fp as f64 / (1u64 << FP) as f64
}
fn px(m: &Market, tick: i32) -> f64 {
    m.price(tick) as f64 / PRICE_ONE as f64
}
/// A yearly rate in percent from the stored per-second rate.
pub fn apr(rate: u128) -> f64 {
    rate as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0
}

/// One side's numbers as prices (quote per base) for a relay scaled by `keep` (1 = today's).
fn bounds(m: &Market, d: usize, keep: f64) -> (Option<f64>, Option<f64>) {
    let sd = atoms(m.debt[d].sd);
    if sd == 0.0 {
        return (None, None);
    }
    let k = m.k as f64 * keep * keep;
    let r = m.res[d] as f64 * keep;
    let b = m.band(d).0 as f64;
    let as_price = |z: f64| -> Option<f64> {
        if z <= 0.0 {
            return None;
        }
        // Longs (quote debt): covered above z^2/K. Shorts: covered below K/z^2.
        Some(if d == QUOTE { z * z / k } else { k / (z * z) })
    };
    (as_price(r - sd), as_price(r + b - sd))
}

pub struct Recorder {
    pub m: Market,
    /// The outside price of a driven scenario, drawn beside the relay's.
    pub outside: Option<f64>,
    frames: Vec<String>,
    n: usize,
}

impl Recorder {
    pub fn new(m: Market) -> Recorder {
        let mut r = Recorder { m, outside: None, frames: vec![], n: 0 };
        r.snap("start", None, None);
        r
    }
    /// Apply an action and record the market after it.
    pub fn act(&mut self, a: Action) -> bool {
        let r = self.m.apply(&a);
        if let Action::NewBlock { .. } = a {
            return true;
        }
        let by = Market::actor(&a).map(|i| self.m.names[i].clone());
        let text = self.describe(&a);
        self.snap(&text, by.as_deref(), r.as_ref().err().map(|e| e.0));
        r.is_ok()
    }
    pub fn block(&mut self, dt: u64) {
        self.act(Action::NewBlock { dt });
    }
    fn name(&self, a: Acct) -> &str {
        &self.m.names[a]
    }
    fn describe(&self, a: &Action) -> String {
        let m = &self.m;
        match *a {
            Action::NewBlock { dt } => format!("{dt} s pass"),
            Action::Poke { acct } => format!("{} sends an action that does nothing itself", self.name(acct)),
            Action::Trade { acct, sell, amount, .. } => format!("{} sells {} {}", self.name(acct), amount, tok(sell)),
            Action::Post { acct, hold, tick, amount } => format!("{} rests {} of {} {} at {:.4}", self.name(acct), if hold == QUOTE { "a bid" } else { "an ask" }, amount, tok(hold), px(m, tick)),
            Action::Cancel { acct, hold, tick } => format!("{} cancels the {} at {:.4}", self.name(acct), if hold == QUOTE { "bid" } else { "ask" }, px(m, tick)),
            Action::Borrow { acct, debt, amount, level } => format!("{} borrows {} {} at ratio level {}", self.name(acct), amount, tok(debt), level),
            Action::Repay { acct, debt, ppm } => format!("{} repays {}% of its {} debt", self.name(acct), ppm / 10_000, tok(debt)),
            Action::SetLevel { acct, debt, level } => format!("{} moves its {} debt to ratio level {}", self.name(acct), tok(debt), level),
            Action::AddEquity { acct, shares } => format!("{} adds relay equity ({} shares)", self.name(acct), shares),
            Action::RequestRedeem { acct, shares } => format!("{} gives notice to redeem {} relay shares", self.name(acct), shares),
            Action::CancelRedeem { acct } => format!("{} withdraws its redemption notice", self.name(acct)),
            Action::TransferShares { acct, to, shares } => format!("{} hands {} relay shares to {}", self.name(acct), shares, self.name(to)),
            Action::ClaimInterest { acct, token } => format!("{} claims its {} interest", self.name(acct), tok(token)),
            Action::ClaimRedeemed { acct } => format!("{} takes what its pending shares have been paid", self.name(acct)),
        }
    }
    fn event(&self, e: &Event) -> String {
        let m = &self.m;
        let side = |d: usize| if d == QUOTE { "longs" } else { "shorts" };
        match e {
            Event::Batch(b) => {
                let c = 1 - b.side;
                let price = if b.bought == 0 {
                    None
                } else if b.side == QUOTE {
                    Some(b.bought as f64 / b.sold as f64)
                } else {
                    Some(b.sold as f64 / b.bought as f64)
                };
                let levels: Vec<String> = b.levels.iter().map(|l| format!("[{},{},{},{},{},{}]", l.tick, l.debt, l.collateral, l.charge, l.surplus, l.shortfall)).collect();
                format!(
                    "{{\"k\":\"batch\",\"cause\":{},\"side\":{},\"levels\":[{}],\"sold\":{},\"bought\":{},\"price\":{},\"fromRelay\":{},\"fromOrders\":{},\"crossed\":{},\"writtenOff\":{},\"charged\":{},\"fee\":{},\"displacer\":{},\"displacerPaid\":{},\"txt\":{}}}",
                    q(b.cause),
                    b.side,
                    levels.join(","),
                    b.sold,
                    b.bought,
                    opt(price),
                    b.from_relay,
                    b.from_orders,
                    b.crossed,
                    b.written_off,
                    b.charged,
                    b.fee,
                    b.displacer.map_or("null".into(), |a| q(self.name(a))),
                    b.displacer_paid,
                    q(&format!(
                        "Liquidation batch ({}): {} ratio level{} of the {} covered. {} {} of debt bought for {} {} at one price{}: {} from the relay, {} from resting orders{}.{}",
                        b.cause,
                        b.levels.len(),
                        if b.levels.len() == 1 { "" } else { "s" },
                        side(b.side),
                        b.bought,
                        tok(b.side),
                        b.sold,
                        tok(c),
                        price.map_or(String::new(), |p| format!(" ({:.4} quote per base)", p)),
                        b.from_relay,
                        b.from_orders,
                        if b.crossed > 0 { format!(", {} crossed with the other side", b.crossed) } else { String::new() },
                        match b.displacer {
                            Some(a) => format!(" The displaced were charged spot ({} {}); {} paid the other {}.", b.charged, tok(c), self.name(a), b.displacer_paid),
                            None => String::new(),
                        } + &if b.partial_ppm > 0 { format!(" PARTIAL: only {:.2}% of each level was covered; the rest keeps its collateral and moves from ratio level {} to {}.", b.partial_ppm as f64 / 10_000.0, b.moved[0].0, b.moved[0].1) } else { String::new() }
                    ))
                )
            }
            Event::Interest { side: d, charged, to_band, to_equity, .. } => format!(
                "{{\"k\":\"interest\",\"side\":{},\"charged\":{},\"toBand\":{},\"toEquity\":{},\"txt\":{}}}",
                d,
                f(atoms(*charged)),
                f(atoms(*to_band)),
                f(atoms(*to_equity)),
                q(&format!("Interest on {} debt: {:.2} charged, {:.2} to orders in the band, {:.2} to relay equity.", tok(*d), atoms(*charged), atoms(*to_band), atoms(*to_equity)))
            ),
            Event::Rate { side: d, old, new, steps, .. } => format!("{{\"k\":\"rate\",\"side\":{},\"txt\":{}}}", d, q(&format!("Rate on {} debt: {:.2}% to {:.2}% a year in {} step{}.", tok(*d), apr(*old), apr(*new), steps, if *steps == 1 { "" } else { "s" }))),
            Event::VirtualLiquidation { side: d, levels, at, gap, .. } => format!("{{\"k\":\"virtual\",\"side\":{},\"txt\":{}}}", d, q(&format!("Catch-up: {} level{} of the {} reached the maintenance bound {} s into a gap of {} s and {} liquidated at that moment.", levels.len(), if levels.len() == 1 { "" } else { "s" }, side(*d), at, gap, if levels.len() == 1 { "was" } else { "were" }))),
            Event::Loss { token, amount, why, bearer, .. } => format!("{{\"k\":\"loss\",\"txt\":{}}}", q(&format!("LOSS of {} {}: {}. Carried by {}.", amount, tok(*token), why, bearer))),
            Event::Redeemed { .. } if m.p.redeem_rule == RedeemRule::DailyLimit => String::new(),
            Event::Redeemed { shares, paid, fallback } => format!(
                "{{\"k\":\"redeemed\",\"txt\":{}}}",
                q(&format!("Redemption takes effect: {} shares paid {} base and {} quote{}.", shares, paid[0], paid[1], if *fallback { " (a share of the reserves AFTER the covers: the opening reserves could not be paid)" } else if m.p.redemption_pay == RedemptionPay::AfterCovers { " (a share of the reserves as they stand after the covers of this step)" } else { "" }))
            ),
            Event::Trade { acct, sell, amount, fee, surcharge, out, relay_out, book_out, stopped, .. } => format!(
                "{{\"k\":\"trade\",\"txt\":{}}}",
                q(&format!("{} sold {} {} for {} {} ({} from the relay, {} from resting orders); taker fee {}{}.{}", self.name(*acct), amount, tok(*sell), out, tok(1 - sell), relay_out, book_out, fee, if m.dir_on() { format!(", of which {} surcharge", surcharge) } else { String::new() }, if *stopped > 0 { format!(" The order STOPPED at a liquidation level: {} {} of it did not trade (it gave no limit that covers crossing the level).", stopped, tok(*sell)) } else { String::new() }))
            ),
            Event::Cancelled { acct, hold, size, refund, .. } => {
                let filled = size - refund;
                format!(
                    "{{\"k\":\"cancel\",\"txt\":{}}}",
                    q(&if filled == 0 {
                        format!("{}'s order left in cash: {} {}.", self.name(*acct), refund, tok(*hold))
                    } else {
                        format!("{}'s order was filled by the cover its cancel caused: {} {} of it was sold at its own price, {} came back in cash.", self.name(*acct), filled, tok(*hold), refund)
                    })
                )
            }
            Event::Posted { .. } | Event::SharesMoved { .. } => String::new(),
            Event::Borrowed { acct, side: d, amount, level } => format!("{{\"k\":\"borrow\",\"txt\":{}}}", q(&format!("{} now owes on the {} side; borrowed {} {}, ratio level {}.", self.name(*acct), side(*d), amount, tok(*d), level))),
            Event::Repaid { acct, side: d, paid } => format!("{{\"k\":\"repay\",\"txt\":{}}}", q(&format!("{} repaid {} {}.", self.name(*acct), paid, tok(*d)))),
            Event::Releveled { acct, from, to, .. } => format!("{{\"k\":\"level\",\"txt\":{}}}", q(&format!("{} {} collateral: ratio level {} to {}.", self.name(*acct), if to > from { "added" } else { "withdrew" }, from, to))),
            Event::EquityAdded { acct, shares, paid } => format!("{{\"k\":\"equity\",\"txt\":{}}}", q(&format!("{} added {} base and {} quote to the relay for {} shares.", self.name(*acct), paid[0], paid[1], shares))),
            Event::RedeemRequested { acct, shares, hour } if m.p.redeem_rule == RedeemRule::DailyLimit => {
                format!("{{\"k\":\"notice\",\"txt\":{}}}", q(&format!("{} asked to redeem {} shares: they wait in the queue and first take part in the daily moment {} s from now.", self.name(*acct), shares, (hour * 3600).saturating_sub(m.now))))
            }
            Event::RedeemRequested { acct, shares, hour } => {
                format!("{{\"k\":\"notice\",\"txt\":{}}}", q(&format!("{} gave notice: {} shares leave the relay at hour {} ({} s from now).", self.name(*acct), shares, hour, hour * 3600 - m.now)))
            }
            Event::RedeemCancelled { acct, shares } => format!("{{\"k\":\"notice\",\"txt\":{}}}", q(&format!("{} withdrew the notice on {} shares.", self.name(*acct), shares))),
            Event::RedeemMoment { day, pending, limit, left, carried, cut, paid } => format!(
                "{{\"k\":\"redeemed\",\"txt\":{}}}",
                q(&format!("Daily redemption moment {}: {} shares were pending, the day's limit is {}; {} left for {} base and {} quote, pro rata; {} carry over{}.", day, pending, limit, left, paid[0], paid[1], carried, if *cut > 0 { format!(" ({} held back by the debt limit)", cut) } else { String::new() }))
            ),
            Event::Netted { acct, shares, paid } => format!("{{\"k\":\"equity\",\"txt\":{}}}", q(&format!("{}'s deposit took over {} pending shares: it paid {} base and {} quote to the redeemers; the reserves did not change.", self.name(*acct), shares, paid[0], paid[1]))),
            Event::RedeemClaimed { acct, paid } => format!("{{\"k\":\"claim\",\"txt\":{}}}", q(&format!("{} took {} base and {} quote paid to its pending shares.", self.name(*acct), paid[0], paid[1]))),
            Event::LimitCover { side: d, tick, debt } => format!("{{\"k\":\"limit\",\"txt\":{}}}", q(&format!("Ratio level {} of the {} ({} of debt) was covered because of the debt limit alone.", tick, side(*d), debt))),
            Event::InterestClaimed { acct, token, amount } => format!("{{\"k\":\"claim\",\"txt\":{}}}", q(&format!("{} was paid {} {} of interest.", self.name(*acct), amount, tok(*token)))),
        }
    }
    fn snap(&mut self, text: &str, by: Option<&str>, refused: Option<&str>) {
        let m = &self.m;
        let mut s = String::new();
        write!(s, "{{\"i\":{},\"block\":{},\"t\":{},\"act\":{},\"by\":{},\"refused\":{},", self.n, m.block, m.now, q(text), by.map_or("null".into(), q), refused.map_or("null".into(), q)).unwrap();
        let price = m.res[1] as f64 / m.res[0] as f64;
        write!(s, "\"x\":{},\"y\":{},\"price\":{},", m.res[0], m.res[1], f(price)).unwrap();
        // The fee as a spread: what a small trade gets on each side.
        let (fee_buy, fee_sell) = (m.marginal_fee_ppm(QUOTE), m.marginal_fee_ppm(BASE));
        let avg = |v: i64| if m.dir_on() { Some(2f64.powf(v as f64 / 281474976710656.0)) } else { None };
        write!(
            s,
            "\"ask\":{},\"bid\":{},\"feeBuy\":{},\"feeSell\":{},\"slow\":{},\"fast\":{},\"dev\":{},\"out\":{},\"sur\":[{},{}],",
            f(price / (1.0 - fee_buy as f64 / 1e6)),
            f(price * (1.0 - fee_sell as f64 / 1e6)),
            fee_buy,
            fee_sell,
            opt(avg(m.avg.slow)),
            opt(if m.p.dir.mode == FeeMode::B { avg(m.avg.fast) } else { None }),
            opt(if m.dir_on() { Some(m.sigma_q32() as f64 / 61_655_541.0) } else { None }),
            opt(self.outside),
            f(atoms(m.surcharge[0])),
            f(atoms(m.surcharge[1]))
        )
        .unwrap();
        // The book: [holds, price, size, in band, makers]
        let mut rows = vec![];
        for h in 0..2 {
            for (t, l) in &m.book[h] {
                rows.push(format!("[{},{},{},{},{}]", h, f(px(m, *t)), l.out, u8::from(m.in_band(h, *t)), l.makers.len()));
            }
        }
        write!(s, "\"book\":[{}],\"sides\":[", rows.join(",")).unwrap();
        for d in 0..2 {
            let db = &m.debt[d];
            let sd = atoms(db.sd);
            let (creation, maint) = bounds(m, d, 1.0);
            // A level as a price: the price at which its collateral equals its debt.
            let level_price = |j: i32| -> f64 {
                let r = db.shares as f64 * m.price(j) as f64 / (db.sd as f64 * (1u64 << FP) as f64);
                if d == QUOTE {
                    1.0 / r
                } else {
                    r
                }
            };
            let levels: Vec<String> = db.levels.iter().map(|(j, l)| format!("[{},{},{},{},{}]", j, f(level_price(*j)), f(sd * l.units as f64 / db.shares as f64), l.locked, l.members.len())).collect();
            let edge = db.levels.keys().next().map(|j| level_price(*j));
            let edge = match m.p.band_edge {
                BandEdge::RMin => edge,
                BandEdge::RelayCover => creation,
            };
            write!(
                s,
                "{}{{\"limit\":{},\"atLimit\":{},\"sd\":{},\"util\":{},\"rate\":{},\"band\":{},\"edge\":{},\"creation\":{},\"maint\":{},\"levels\":[{}],\"cumCharged\":{},\"cumBand\":{},\"cumEq\":{}}}",
                if d == 0 { "" } else { "," },
                m.debt_limit(d).map_or("null".into(), |l| l.to_string()),
                m.at_limit(d),
                f(sd),
                f(sd / m.res[d] as f64 * 100.0),
                f(apr(db.rate)),
                m.band(d).0,
                opt(edge),
                opt(creation),
                opt(maint),
                levels.join(","),
                f(atoms(db.cum_charged)),
                f(atoms(db.cum_band)),
                f(atoms(db.cum_equity))
            )
            .unwrap();
        }
        // Pending redemptions with the bounds each will bring, at today's reserves.
        let mut pend = vec![];
        let mut gone = 0u64;
        for (hour, who) in &m.pending {
            let n: u64 = who.values().sum();
            gone += n;
            let keep = (m.eq_total - gone) as f64 / m.eq_total as f64;
            let (cq, mq) = bounds(m, QUOTE, keep);
            let (cb, mb) = bounds(m, BASE, keep);
            pend.push(format!("{{\"at\":{},\"shares\":{},\"keep\":{},\"longCreation\":{},\"longMaint\":{},\"shortCreation\":{},\"shortMaint\":{}}}", hour * 3600, n, f(keep), opt(cq), opt(mq), opt(cb), opt(mb)));
        }
        if m.p.redeem_rule == RedeemRule::DailyLimit {
            pend.clear();
        }
        write!(s, "],\"shares\":{},\"pending\":[{}],", m.eq_total, pend.join(",")).unwrap();
        // The pending pool of the daily rule: the queue, today's limit, what the next moment pays at this step's reserves, the carry-over.
        if m.p.redeem_rule == RedeemRule::DailyLimit {
            let pending = m.rq.shares;
            let waiting = m.rq_pending_total() - pending;
            let limit = ((m.eq_total as u128 * m.p.redeem_limit_ppm as u128 / PPM) as u64).max(1);
            let pays = pending.min(limit);
            let amt = |r: u64| (r as u128 * pays as u128 / m.eq_total as u128) as u64;
            let (mut pool, mut left, mut days) = (m.eq_total as f64, (pending - pays) as f64, 0u32);
            pool -= pays as f64;
            while left >= 1.0 && days < 999 {
                let n = left.min((pool * m.p.redeem_limit_ppm as f64 / 1e6).max(1.0));
                left -= n;
                pool -= n;
                days += 1;
            }
            let mut queue = vec![];
            for a in 0..m.eq.len() {
                let mine = m.rq_pending_of(a);
                let due = m.rq_view(a).1;
                if mine > 0 || due != [0, 0] {
                    queue.push(format!("[{},{},{},{},{}]", q(self.name(a)), mine, if pending > 0 { (mine as u128 * pays as u128 / pending.max(1) as u128) as u64 } else { 0 }, due[0], due[1]));
                }
            }
            write!(
                s,
                "\"rq\":{{\"pending\":{},\"waiting\":{},\"limitPpm\":{},\"limit\":{},\"pays\":{},\"paysAmt\":[{},{}],\"carry\":{},\"days\":{},\"nextAt\":{},\"left\":{},\"netted\":{},\"held\":[{},{}],\"queue\":[{}]}},",
                pending,
                waiting,
                m.p.redeem_limit_ppm,
                limit,
                pays,
                amt(m.res[0]),
                amt(m.res[1]),
                pending - pays,
                days,
                (m.now / m.p.redeem_day + 1) * m.p.redeem_day,
                m.rq.left,
                m.rq.netted,
                m.rq.held[0],
                m.rq.held[1],
                queue.join(",")
            )
            .unwrap();
        }
        write!(s, "\"fees\":[{},{}],\"loss\":[{},{}],", f(atoms(m.fees[0])), f(atoms(m.fees[1])), f(atoms(m.loss[0])), f(atoms(m.loss[1]))).unwrap();
        let ev: Vec<String> = m.events.iter().map(|e| self.event(e)).filter(|e| !e.is_empty()).collect();
        write!(s, "\"ev\":[{}]}}", ev.join(",")).unwrap();
        self.frames.push(s);
        self.n += 1;
    }
    /// The run as one JSON document.
    pub fn finish(self, id: &str, title: &str, look: &str) -> String {
        let p = &self.m.p;
        format!(
            "{{\"id\":{},\"title\":{},\"look\":{},\"target\":{},\"accounts\":[{}],\"switches\":{},\"frames\":[\n{}\n]}}\n",
            q(id),
            q(title),
            q(look),
            f(p.util_target_ppm as f64 / 10_000.0),
            self.m.names.iter().map(|n| q(n)).collect::<Vec<_>>().join(","),
            q(&format!(
                "fee setting: {}; grid base {}; ratio step {} ticks; taker fee {}%, {} both bounds; relay equity's cut of interest {}%; {}; {}; rate period {} s; band edge {:?}; pay {:?}; a borrow always pays for the covers it causes; a cancel or withdrawal {}; displacement on trades {}; catch-up in a gap liquidates at {:?}",
                match p.dir.mode {
                    FeeMode::Flat => "FLAT (today's: the base fee on every trade, both ways)".to_string(),
                    FeeMode::A => format!("DIRECTIONAL, setting A (towards the slow average free; away twice the base fee, plus a surcharge beyond {} deviation(s) that grows x{:.2} per deviation, capped at {}%; on the relay's part only; resting orders' fills and covers pay the base fee); slow average {} s, deviation from price changes sampled every {} s over {} s, floor {}%", p.dir.start_steps as f64 / p.dir.steps_per_dev as f64, 2f64.powf(p.dir.growth_milli as f64 / 1000.0), p.dir.cap_ppm as f64 / 1e4, p.dir.slow_window, p.dir.vol_sample, p.dir.vol_window, p.dir.vol_floor_ppm as f64 / 1e4),
                    FeeMode::B => format!("DIRECTIONAL, setting B (the base fee both ways; the side the fast average has run to against the slow pays a surcharge beyond {} deviation(s) of gap, x{:.2} per deviation, capped at {}%; on the relay's part only; resting orders' fills and covers pay the base fee); fast average {} s, slow {} s, deviation sampled every {} s over {} s, floor {}%", p.dir.start_steps as f64 / p.dir.steps_per_dev as f64, 2f64.powf(p.dir.growth_milli as f64 / 1000.0), p.dir.cap_ppm as f64 / 1e4, p.dir.fast_window, p.dir.slow_window, p.dir.vol_sample, p.dir.vol_window, p.dir.vol_floor_ppm as f64 / 1e4),
                },
                1.0 + p.tick_num as f64 / p.tick_den as f64,
                p.ratio_stride,
                p.taker_fee_ppm as f64 / 10_000.0,
                if p.fee_in_bounds { "counted inside" } else { "NOT counted in" },
                p.equity_cut_ppm / 10_000,
                if p.redeem_rule == RedeemRule::DailyLimit { format!("redemption rate limited: one moment every {} h, at most {}% of the pool's shares at it, pro rata, the rest carried over; cutoff {} s; a request {} be withdrawn; a deposit {} waiting shares", p.redeem_day / 3600, p.redeem_limit_ppm as f64 / 1e4, p.redeem_cutoff, if p.redeem_cancel { "can" } else { "cannot" }, if p.deposit_nets { "first takes over" } else { "does not net" }) } else { format!("redemption on {} h notice, each request whole (the older form)", p.redemption_delay / 3600) },
                if p.debt_limit_ppm == 0 { "no debt limit".to_string() } else { format!("debt limit {} of the relay's reserve of the asset owed (a borrow past it refused, the rate stepping up while at it{}{})", p.debt_limit_ppm as f64 / 1e6, if p.limit_cover { "; the weakest covered down to it at the time step" } else { "; no forced cover" }, if p.limit_cuts_redemption { "; the redemption cut back to it" } else { "" }) },
                p.rate_period,
                p.band_edge,
                p.pay_rule,
                if p.displacer_pays { "goes through only if its account can pay the displacement it causes, else it is refused" } else { "displaces at the batch price (displacement OFF)" },
                if p.displacer_pays_trades { if p.partial_cover { "ON (a trade stops at a liquidation level unless its limit covers the crossing; an order with no limit stops); PARTIAL LIQUIDATION by minimum cover ON" } else { "ON (a trade stops at a liquidation level unless its limit covers the crossing; an order with no limit stops); liquidation is of whole levels" } } else { "OFF" },
                p.catch_up_trigger
            )),
            self.frames.join(",\n")
        )
    }
}
