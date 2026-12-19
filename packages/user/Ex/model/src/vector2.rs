//! vectors-2.md: what stage 2 adds to the vector format, and its coverage
//! lists. A vector whose `config` has `open` is a STAGE 2 vector: its
//! `expect` carries events 7 to 17 merged into the fixed order, a take's
//! result carries the four new fields, two steps with one `time` are one
//! block, and `final.queries` gains the stage 2 answers. A vector without it
//! is a stage 1 vector and reads exactly as stage 1 wrote it (a stage 2
//! build plays it with every part closed and ignores what stage 2 adds).

use crate::ledger::{kind, Address, EX};
use crate::model::{Action, Event, Model, Outcome};
use crate::params::MarginParams;
use crate::stage2::{event_place, Action2, Event2};
use serde_json::{json, Map, Value};

type R<T> = Result<T, String>;

fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

fn small(v: &Value, name: &str) -> R<u32> {
    v.get(name)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| format!("`{name}`: not a small number"))
}

pub fn is_stage2(v: &Value) -> bool {
    v.get("config").and_then(|c| c.get("open")).is_some()
}

/// `MarginParams` as an object, every field in the schema's order.
pub fn params_json(p: &MarginParams) -> Value {
    let mut o = Map::new();
    for (name, v) in p.fields() {
        o.insert(
            name.into(),
            if name == "protectWeakest" {
                json!(v != 0)
            } else {
                json!(v)
            },
        );
    }
    Value::Object(o)
}

/// Reads the fields an object states over `from`. `whole`: every field must be there.
pub fn params(v: &Value, from: MarginParams, whole: bool) -> R<MarginParams> {
    let o = v.as_object().ok_or("`params`: not an object")?;
    let mut p = from;
    for (name, x) in o {
        let n = match x {
            Value::Bool(b) => *b as u64,
            other => other
                .as_u64()
                .ok_or(format!("`params.{name}`: not a number"))?,
        };
        if !p.set(name, n) {
            return Err(format!(
                "`params.{name}`: no such field, or the value does not fit"
            ));
        }
    }
    if whole {
        if let Some((name, _)) = from
            .fields()
            .iter()
            .find(|(name, _)| !o.contains_key(*name))
        {
            return Err(format!("`params`: `{name}` is missing"));
        }
    }
    Ok(p)
}

/// `config.built` (model only), `config.params` and `config.open`: the
/// driver sends `setParams(0, ..)` and `setOpen(..)` as `ex` before step 0.
pub fn setup(v: &Value, m: &mut Model) -> R<()> {
    let Some(c) = v.get("config") else {
        return Ok(());
    };
    if let Some(b) = c.get("built") {
        if v.get("modelOnly").is_none() {
            return Err(
                "`config.built` is for a vector marked `modelOnly`: a build has the parts it has"
                    .into(),
            );
        }
        m.s2.built = b
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("`config.built`")?;
    }
    // `config.byHand` (run 5): the defaults are put into the state BY HAND, past rule 21's
    // tie (they must still be valid otherwise). No action can make such a state; only a
    // vector marked `modelOnly` may ask for it (K6's accounting needs a default to book).
    if c.get("byHand").and_then(Value::as_bool) == Some(true) {
        if v.get("modelOnly").is_none() {
            return Err("`config.byHand` is for a vector marked `modelOnly`: rule 21 refuses such parameters".into());
        }
        let p = c
            .get("params")
            .ok_or("`config.byHand` without `config.params`")?;
        let params = params(p, MarginParams::default(), false)?;
        if !params.valid(m.max_levels, crate::Faults::NONE) {
            return Err("`config.params`: bad params".into());
        }
        m.s2.defaults = params;
        // `config.noBooking` (run 5, the 22:30 decision, H): THE SERVICE'S RULE in such a
        // state: a position K1 cannot cover in full is left outside; K6 books nothing.
        m.s2.no_booking = c.get("noBooking").and_then(Value::as_bool) == Some(true);
    } else if let Some(p) = c.get("params") {
        let params = params(p, MarginParams::default(), false)?;
        m.apply(
            0,
            EX,
            &Action::Two(Action2::SetParams { market: 0, params }),
        )
        .map_err(|t| format!("`config.params`: {t}"))?;
    }
    if let Some(o) = c.get("open") {
        let bits = o
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("`config.open`")?;
        m.apply(0, EX, &Action::Two(Action2::SetOpen { bits }))
            .map_err(|t| format!("`config.open`: {t}"))?;
    }
    Ok(())
}

fn order(a: &Value) -> R<u64> {
    match a.get("order") {
        Some(Value::String(t)) => t.parse().map_err(|_| format!("`order`: not a u64: {t}")),
        Some(Value::Number(n)) => n.as_u64().ok_or("`order`: not a u64".to_string()),
        _ => Err("missing `order`".to_string()),
    }
}

/// The actions actions-2.md adds; `None`: not one of them.
pub fn action(name: &str, a: &Value) -> R<Option<Action>> {
    let market = || small(a, "market");
    Ok(Some(Action::Two(match name {
        "openMargin" => Action2::OpenMargin {
            market: market()?,
            token: small(a, "token")?,
        },
        "credit" => Action2::Credit { market: market()? },
        "claimExit" => Action2::ClaimExit { market: market()? },
        "cancelExit" => Action2::CancelExit { market: market()? },
        "poke" => Action2::Poke { market: market()? },
        "setOpen" => Action2::SetOpen {
            bits: small(a, "bits")?,
        },
        "cover" => Action2::Cover {
            market: market()?,
            max: small(a, "max")?,
        },
        "payBack" => {
            let amount = a
                .get("amount")
                .and_then(Value::as_str)
                .and_then(|t| t.parse().ok())
                .ok_or("`amount`: not an amount")?;
            let limit = a.get("worstPrice").ok_or("missing `worstPrice`")?;
            let part = |name: &str| {
                limit
                    .get(name)
                    .and_then(Value::as_str)
                    .and_then(|t| t.parse().ok())
                    .ok_or(format!("`worstPrice.{name}`: not an amount"))
            };
            Action2::PayBack {
                market: market()?,
                amount,
                worst_price: crate::Ratio {
                    quote: part("quote")?,
                    base: part("base")?,
                },
            }
        }
        "giveNotice" => Action2::GiveNotice { order: order(a)? },
        "endNotice" => Action2::EndNotice { order: order(a)? },
        "setParams" => Action2::SetParams {
            market: market()?,
            params: params(
                a.get("params").ok_or("missing `params`")?,
                MarginParams::default(),
                true,
            )?,
        },
        _ => return Ok(None),
    })))
}

pub fn action_json(a: &Action2) -> (&'static str, Value) {
    let args = match a {
        Action2::OpenMargin { market, token } => json!({ "market": market, "token": token }),
        Action2::Credit { market }
        | Action2::ClaimExit { market }
        | Action2::CancelExit { market }
        | Action2::Poke { market } => json!({ "market": market }),
        Action2::SetOpen { bits } => json!({ "bits": bits }),
        Action2::SetParams { market, params } => {
            json!({ "market": market, "params": params_json(params) })
        }
        Action2::Cover { market, max } => json!({ "market": market, "max": max }),
        Action2::GiveNotice { order } | Action2::EndNotice { order } => {
            json!({ "order": s(order) })
        }
        Action2::PayBack {
            market,
            amount,
            worst_price,
        } => {
            json!({ "market": market, "amount": s(amount), "worstPrice": { "quote": s(worst_price.quote), "base": s(worst_price.base) } })
        }
    };
    (a.name(), args)
}

pub fn event2(e: &Event2) -> Value {
    let (name, fields) = match e {
        Event2::DebtChanged {
            market,
            token,
            debt,
            shares,
            rate_ppm,
            stepped,
            notice_until,
            acc,
            lend_in,
            owed,
            earn,
            weak,
            time,
        } => (
            "debtChanged",
            json!([
                market,
                token,
                s(debt),
                s(shares),
                rate_ppm,
                stepped,
                notice_until,
                s(acc),
                s(lend_in),
                s(owed),
                earn.0,
                earn.1,
                s(weak.0),
                s(weak.1),
                time
            ]),
        ),
        Event2::ClockChanged {
            market,
            slow,
            time,
            turn,
        } => ("clockChanged", json!([market, s(slow), time, turn])),
        Event2::PositionChanged {
            account,
            market,
            held,
            shares,
            lend_orders,
        } => (
            "positionChanged",
            json!([
                account,
                market,
                s(held[0]),
                s(held[1]),
                s(shares[0]),
                s(shares[1]),
                lend_orders
            ]),
        ),
        Event2::QueueChanged {
            market,
            generation,
            qr,
            qs,
            acc,
            retired,
            paid_at,
            open,
        } => (
            "queueChanged",
            json!([
                market,
                generation,
                s(qr),
                s(qs),
                s(acc[0]),
                s(acc[1]),
                s(retired),
                paid_at,
                open
            ]),
        ),
        Event2::ExitChanged {
            account,
            market,
            generation,
            stake,
            acc0,
            taken,
            owed,
            shares_in,
            burnt,
        } => (
            "exitChanged",
            json!([
                account,
                market,
                generation,
                s(stake),
                s(acc0[0]),
                s(acc0[1]),
                s(taken[0]),
                s(taken[1]),
                s(owed[0]),
                s(owed[1]),
                s(shares_in),
                s(burnt)
            ]),
        ),
        Event2::LendChanged {
            market,
            side,
            price,
            generation,
            sl,
            sn,
            e,
            due,
            base,
            sn0,
            e0,
            base0,
            gacc,
            snap_a,
        } => (
            "lendChanged",
            json!([
                market,
                side,
                price.0,
                price.1,
                generation,
                s(sl),
                s(sn),
                s(e),
                s(due),
                base,
                s(sn0),
                s(e0),
                base0,
                s(gacc),
                s(snap_a)
            ]),
        ),
        Event2::LendOrderChanged {
            account,
            order,
            sl,
            gacc0,
            ifix,
            itaken,
            notice_ends,
        } => (
            "lendOrderChanged",
            json!([
                account,
                s(order),
                s(sl),
                s(gacc0),
                s(ifix),
                s(itaken),
                notice_ends
            ]),
        ),
        Event2::ParamsChanged { market, params } => {
            ("paramsChanged", json!([market, params_json(params)]))
        }
        Event2::Covered {
            market,
            token,
            sold,
            raised,
            penalty,
            time,
        } => (
            "covered",
            json!([market, token, s(sold), s(raised), s(penalty), time]),
        ),
        Event2::LossBooked {
            market,
            token,
            amount,
            to_lost,
        } => ("lossBooked", json!([market, token, s(amount), s(to_lost)])),
        Event2::CoverShort {
            market,
            token,
            short,
            time,
        } => ("coverShort", json!([market, token, s(short), time])),
        Event2::CoverTraded(_) => {
            unreachable!("a cover's event 3 is written as stage 1's `traded`")
        }
        Event2::OpenChanged {
            open,
            built,
            borrow_since,
        } => ("openChanged", json!([open, built, borrow_since])),
        Event2::CoversFirst {
            account,
            market,
            action,
            token,
            amount,
            order,
        } => (
            "coversFirst",
            json!([account, market, action, token, s(amount), s(order)]),
        ),
    };
    json!({ "name": name, "fields": fields })
}

fn number(e: &Event) -> u8 {
    match e {
        Event::MarketCreated { .. } => 0,
        Event::PoolChanged { .. } => 1,
        Event::LevelChanged { .. } => 2,
        Event::Traded { .. } => 3,
        Event::OrderChanged { .. } => 4,
        Event::ConfigChanged { .. } => 6,
    }
}

/// The events of an action, 0 to 17, in the FIXED order of actions-2.md
/// section 5. Events of one number keep the order they were made in.
pub fn events(out: &Outcome, one: impl Fn(&Event) -> Value) -> Vec<Value> {
    let mut all: Vec<(usize, Value)> = out
        .events
        .iter()
        .map(|e| (event_place(number(e)), one(e)))
        .collect();
    all.extend(out.more.events.iter().map(|e| match e {
        Event2::CoverTraded(traded) => (e.place(), one(traded)),
        other => (other.place(), event2(other)),
    }));
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, v)| v).collect()
}

/// What a take's result gains.
pub fn take_more(out: &Outcome, result: &mut Value) {
    if let (Some(t), Some(o)) = (out.more.take, result.as_object_mut()) {
        o.insert("borrowed".into(), s(t.borrowed));
        o.insert("repaid".into(), s(t.repaid));
        o.insert("covers".into(), json!(t.covers));
        o.insert("stopped".into(), json!(t.stopped));
    }
}

/// The stage 2 answers a driver compares at the end.
pub fn finals(m: &Model, queries: &mut Vec<Value>) {
    let st = &m.s2;
    let names = |p: &MarginParams| {
        p.fields()
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(" ")
    };
    queries.push(json!({ "query": "public { config { open built } }", "answer": { "public": { "config": { "open": st.open, "built": st.built } } } }));
    if st.borrow_since != 0 {
        queries.push(json!({ "query": "public { config { borrowSince } }", "answer": { "public": { "config": { "borrowSince": st.borrow_since } } } }));
    }
    if st.defaults != MarginParams::default() {
        queries.push(json!({ "query": format!("public {{ config {{ defaults {{ {} }} }} }}", names(&st.defaults)), "answer": { "public": { "config": { "defaults": params_json(&st.defaults) } } } }));
    }
    for (id, m2) in &st.markets {
        let mk = &m.markets[id];
        if m2.params != MarginParams::default() {
            queries.push(json!({ "query": format!("public {{ market(id: {id}) {{ params {{ {} }} }} }}", names(&m2.params)), "answer": { "public": { "market": { "params": params_json(&m2.params) } } } }));
        }
        let rr = st.reference_reserves(*id, mk.x, mk.y);
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ clock {{ time slow coverTurn referenceReserves {{ base quote }} }} }} }}"),
            "answer": { "public": { "market": { "clock": { "time": m2.time, "slow": s(m2.slow), "coverTurn": m2.cover_turn, "referenceReserves": { "base": s(rr[0]), "quote": s(rr[1]) } } } } }
        }));
        // The figures of debt, once BORROW is open or anything of them has moved.
        let moved = |d: &crate::stage2::Debt| {
            (
                d.sd,
                d.ds,
                d.icarry,
                d.notice_until,
                d.owed,
                d.a,
                d.lin,
                d.earn_edge,
                d.lost,
            ) != (0, 0, 0, 0, 0, 0, 0, 0, 0)
                || d.rate != m2.params.rate_initial_ppm
        };
        if st.is_open(crate::params::bit::BORROW) || m2.debt.iter().any(moved) {
            let debts: Vec<Value> = [mk.base, mk.quote].into_iter().enumerate().map(|(t, token)| {
                let d = &m2.debt[t];
                let weak = st.weak_figures(*id, t);
                let earning = if d.earn_edge == 0 { Value::Null } else { let p = crate::math::Price::from_rank(d.earn_edge); json!({ "m": p.m, "x": p.x }) };
                let weakest = if weak == (0, 0) { Value::Null } else { json!({ "collateral": s(weak.0), "shares": s(weak.1) }) };
                // PLANTED (LostUnanswered): the query answers nothing lost.
                let lost = if m.faults.has(crate::Fault::LostUnanswered) { 0 } else { d.lost };
                json!({ "token": token, "debt": s(d.sd), "shares": s(d.ds), "ratePpm": d.rate, "stepped": d.stepped, "noticeUntil": d.notice_until, "acc": s(d.a), "lendIn": s(d.lin), "owed": s(d.owed), "lost": s(lost), "earning": earning, "weakest": weakest })
            }).collect();
            queries.push(json!({
                "query": format!("public {{ market(id: {id}) {{ debt {{ token debt shares ratePpm stepped noticeUntil acc lendIn owed lost earning {{ m x }} weakest {{ collateral shares }} }} }} }}"),
                "answer": { "public": { "market": { "debt": debts } } }
            }));
        }
        let q = &m2.queue;
        let live: Vec<Value> = q.live().iter().map(|(g, _)| {
            let gen = &q.gens[g];
            json!({ "generation": g, "waiting": s(gen.qr), "units": s(gen.qs), "accBase": s(gen.acc[0]), "accQuote": s(gen.acc[1]) })
        }).collect();
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ queue {{ generation waiting retired paidAt live {{ generation waiting units accBase accQuote }} }} }} }}"),
            "answer": { "public": { "market": { "queue": { "generation": q.qg, "waiting": s(q.waiting()), "retired": s(q.retired), "paidAt": q.paid_at, "live": live } } } }
        }));
    }
    // The lend index of each side that has one, best first; and what each
    // person's orders of kind LEND gained.
    for id in st.markets.keys() {
        for (side, name) in [(crate::math::BID, "BID"), (crate::math::ASK, "ASK")] {
            let index = m.lend_index(*id, side);
            if index.is_empty() {
                continue;
            }
            let walked = m.walk_w(*id, crate::lend::lent_token(side));
            let edges: Vec<Value> = index.iter().map(|(key, g)| {
                let lg = &st.lend[&(*key, *g)];
                let p = crate::math::Price::from_rank(key.2);
                let lendable = walked.iter().find(|(k, gen, _)| k == key && gen == g).map_or(0, |x| x.2);
                json!({ "node": { "price": { "m": p.m, "x": p.x }, "generation": g, "lendShares": s(lg.sl), "noticedShares": s(lg.sn), "noticeWeight": s(lg.e), "dueShares": s(lg.due), "noticeBase": lg.base, "olderNoticedShares": s(lg.sn0), "olderNoticeWeight": s(lg.e0), "olderNoticeBase": lg.base0, "interestAcc": s(lg.gacc), "snap": s(lg.snap_a), "lendable": s(lendable), "earning": m.earns(*key) } })
            }).collect();
            queries.push(json!({
                "query": format!("public {{ lendBook(market: {id}, side: {name}) {{ edges {{ node {{ price {{ m x }} generation lendShares noticedShares noticeWeight dueShares noticeBase olderNoticedShares olderNoticeWeight olderNoticeBase interestAcc snap lendable earning }} }} }} }}"),
                "answer": { "public": { "lendBook": { "edges": edges } } }
            }));
        }
    }
    let mut lenders: Vec<&String> = st.lend_orders.values().map(|lo| &lo.owner).collect();
    lenders.sort();
    lenders.dedup();
    for account in lenders {
        // Every order of the person (the schema's `orders`); one that is not of kind LEND answers zeros.
        let edges: Vec<Value> = m.orders.iter().filter(|(_, o)| &o.owner == account).map(|(order, _)| {
            let Some(lo) = st.lend_orders.get(order) else {
                return json!({ "node": { "id": s(order), "lendShares": "0", "interestAcc0": "0", "interestFixed": "0", "interestTaken": "0", "noticeEnds": Value::Null, "interest": "0", "earning": false, "free": true } });
            };
            let ends = if lo.notice_ends == 0 { Value::Null } else { json!(lo.notice_ends) };
            json!({ "node": { "id": s(order), "lendShares": s(lo.sl), "interestAcc0": s(lo.gacc0), "interestFixed": s(lo.ifix), "interestTaken": s(lo.itaken), "noticeEnds": ends, "interest": s(m.interest_of(*order)), "earning": lo.sl > 0 && m.lend_size(lo.key, lo.g) > 0 && m.earns(lo.key), "free": m.free_order(*order) } })
        }).collect();
        queries.push(json!({
            "query": format!("me(user: \"{account}\") {{ orders {{ edges {{ node {{ id lendShares interestAcc0 interestFixed interestTaken noticeEnds interest earning free }} }} }} }}"),
            "answer": { "me": { "orders": { "edges": edges } } }
        }));
    }
    for ((account, market), p) in &st.positions {
        queries.push(json!({
            "query": format!("me(user: \"{account}\") {{ position(market: {market}) {{ held {{ base quote }} debtShares lendOrders }} }}"),
            "answer": { "me": { "position": { "held": { "base": s(p.held[0]), "quote": s(p.held[1]) }, "debtShares": [s(p.ds[0]), s(p.ds[1])], "lendOrders": p.lend_orders } } }
        }));
    }
    // The two MARGIN rows of everybody who has one, read from Tokens.
    let mut owners: Vec<(String, u32)> = m
        .ledger
        .rows
        .keys()
        .filter(|(a, _)| a.trustee == EX && a.kind == kind::MARGIN)
        .map(|(a, _)| (a.beneficiary.clone(), a.tag as u32))
        .collect();
    owners.dedup();
    for (account, market) in owners {
        let Some(mk) = m.markets.get(&market) else {
            continue;
        };
        let row = Address::margin(&account, market);
        queries.push(json!({
            "query": format!("me(user: \"{account}\") {{ margin(market: {market}) }}"),
            "answer": { "me": { "margin": [s(m.ledger.balance(&row, mk.base)), s(m.ledger.balance(&row, mk.quote))] } }
        }));
    }
    for ((account, market), e) in &st.exits {
        let (waiting, claimable) = st
            .exit_figures(account, *market)
            .unwrap_or((0, [u64::MAX, u64::MAX]));
        queries.push(json!({
            "query": format!("me(user: \"{account}\") {{ exit(market: {market}) {{ generation stake acc0Base acc0Quote taken {{ base quote }} owed {{ base quote }} sharesIn burnt waiting claimable {{ base quote }} }} }}"),
            "answer": { "me": { "exit": { "generation": e.g, "stake": s(e.stake), "acc0Base": s(e.acc0[0]), "acc0Quote": s(e.acc0[1]), "taken": { "base": s(e.taken[0]), "quote": s(e.taken[1]) }, "owed": { "base": s(e.owed[0]), "quote": s(e.owed[1]) },
                "sharesIn": s(e.shares_in), "burnt": s(e.burnt), "waiting": s(waiting), "claimable": { "base": s(claimable[0]), "quote": s(claimable[1]) } } } }
        }));
    }
}

// ----- coverage ---------------------------------------------------------------

/// The rule names of actions-2.md that the sub-stages built (2a, 2b, 2c, 2f
/// and rules 20, 21) hold: each must be in the `rules` of a stage 2 vector.
pub const RULES2: &[&str] = &[
    "P", "C1", "C2", "C5", "M1", "4n", "6m", "9b", "9m", "12", "18", "18s", "18b", "18c", "19",
    "20", "21", "22", "23", "S2", "I1'", "I5'", "I9", "I10", "I12", "I13", "I14", "C3", "C4", "M2",
    "M3", "M4", "15", "I7", "I8", "K1", "K2", "K3", "K4", "K5", "K6", "14", "C6", "W", "L1", "L2",
    "6L", "7L", "16", "16b", "I11", "I15",
];

/// Every refusal of an action of these sub-stages, as (action, text): each
/// must be the refusal of a step of a stage 2 vector. `take(margin)`: a
/// take with `mode` 1. A text of Tokens (`withdrawMargin` to a balance that
/// rejects) is compared only as a refusal: `*`.
pub const REFUSALS2: &[(&str, &str)] = &[
    ("openMargin", "no market"),
    ("openMargin", "margin not open"),
    ("openMargin", "not this market's token"),
    ("credit", "no market"),
    ("credit", "margin not open"),
    ("toMargin", "no market"),
    ("toMargin", "margin not open"),
    ("toMargin", "not this market's token"),
    ("toMargin", "zero amount"),
    ("toMargin", "insufficient funds"),
    ("toSpot", "no market"),
    ("toSpot", "margin not open"),
    ("toSpot", "not this market's token"),
    ("toSpot", "zero amount"),
    ("toSpot", "insufficient funds"),
    ("withdrawMargin", "no market"),
    ("withdrawMargin", "margin not open"),
    ("withdrawMargin", "not this market's token"),
    ("withdrawMargin", "zero amount"),
    ("withdrawMargin", "insufficient funds"),
    ("withdrawMargin", "*"),
    ("take(margin)", "no market"),
    ("take(margin)", "margin not open"),
    ("take(margin)", "bad side"),
    ("take(margin)", "zero amount"),
    ("take(margin)", "bad price"),
    ("take(margin)", "filled too little"),
    ("take(margin)", "nothing done"),
    ("take(margin)", "borrowing not open"),
    ("take(margin)", "over the margin limit"),
    ("take(margin)", "over the debt limit"),
    ("take(margin)", "debt too small"),
    ("toSpot", "over the margin limit"),
    ("withdrawMargin", "over the margin limit"),
    ("payBack", "no market"),
    ("payBack", "margin not open"),
    ("payBack", "bad price"),
    ("payBack", "nothing owed"),
    ("cover", "no market"),
    ("cover", "not open"),
    ("cover", "bad number"),
    ("cover", "nothing to cover"),
    ("placeLimit", "margin cannot rest"),
    ("placeLimit", "margin not open"),
    ("exitPool", "no market"),
    ("exitPool", "insufficient shares"),
    ("exitPool", "exit queue busy"),
    ("claimExit", "no market"),
    ("claimExit", "not open"),
    ("claimExit", "no exit"),
    ("claimExit", "nothing to claim"),
    ("cancelExit", "no market"),
    ("cancelExit", "not open"),
    ("cancelExit", "no exit"),
    ("poke", "no market"),
    ("placeLimit", "lending not open"),
    ("placeLimit", "borrower cannot lend"),
    ("placeLimit", "lend too small"),
    ("take(margin)", "lender cannot borrow"),
    ("take(margin)", "claim filled lend orders first"),
    ("toMargin", "position too small"),
    ("take(margin)", "position too small"),
    ("toSpot", "position too small"),
    ("withdrawMargin", "position too small"),
    ("payBack", "position too small"),
    ("toMargin", "too little to repay"),
    ("take(margin)", "too little to repay"),
    ("payBack", "too little to repay"),
    ("cancel", "notice needed"),
    ("giveNotice", "no order"),
    ("giveNotice", "not owner"),
    ("giveNotice", "not lendable"),
    ("giveNotice", "notice given"),
    ("giveNotice", "not needed"),
    ("endNotice", "no order"),
    ("endNotice", "no notice"),
    ("setOpen", "not owner"),
    ("setOpen", "not built"),
    ("setOpen", "missing part"),
    ("setParams", "not owner"),
    ("setParams", "no market"),
    ("setParams", "bad params"),
];

/// Texts of rules these sub-stages hold that NO action can reach until a
/// later sub-stage is built, and why. Reported, never counted as covered.
pub const UNREACHABLE2: &[(&str, &str)] = &[
    ("pool is lent out", "rule 18b (`claimExit`): the pool's row runs short only when most of the pool is lent AND most of its shares have been paid out by the queue; the debt limit and the queue's rate keep a vector of ordinary length from it. (7L's, at a lender's `claim`, WAS reached by `lend-earn-pool-short` until run 5's 22:30 decisions: the row ran short of a lender's interest only when a slice had taken the reserve down to what is lent and interest then carried the debt past the reserve. A slice now keeps what is lent within the debt limit (C) and interest is not charged past what the weakest can pay (B, whose test asks the reference reserve to exceed the debt): no vector reaches it under the rules. The crate's test `the_pool_row_short_of_interest` reaches it with the three rules planted off.)"),
];

/// The rule names not looked for yet: rule 17 (2e's `moveLendOrder`, not
/// built) and 2g.
pub const LATER2: &[&str] = &["17", "29", "30", "31", "32"];

fn name(v: &Value) -> String {
    v["name"].as_str().unwrap_or("?").to_string()
}

/// For every rule and refusal of the sub-stages built: the first stage 2
/// vector that reaches it, or none.
pub fn coverage(all: &[Value]) -> Vec<(String, Option<String>)> {
    let stage2: Vec<&Value> = all.iter().filter(|v| is_stage2(v)).collect();
    let mut out = vec![];
    for rule in RULES2 {
        let by = stage2.iter().find(|v| {
            v["rules"]
                .as_array()
                .is_some_and(|r| r.iter().any(|x| x.as_str() == Some(rule)))
        });
        out.push((format!("rule {rule}"), by.map(|v| name(v))));
    }
    for (action, text) in REFUSALS2 {
        let reaches = |v: &&&Value| {
            v["steps"].as_array().is_some_and(|steps| {
                steps.iter().any(|x| {
                    let named = x["action"].as_str().unwrap_or("");
                    let is = match *action {
                        "take(margin)" => {
                            named == "take" && x["args"]["mode"].as_u64().is_some_and(|m| m != 0)
                        }
                        "exitPool" => {
                            named == "exitPool"
                                && v["config"]["open"].as_u64().is_some_and(|o| o & 32 != 0)
                        }
                        other => named == other,
                    };
                    let refused = x["expect"]["refused"].as_str();
                    is && if *text == "*" {
                        refused.is_some_and(|t| {
                            !REFUSALS2
                                .iter()
                                .any(|(a, known)| a == action && known == &t)
                        })
                    } else {
                        refused == Some(text)
                    }
                })
            })
        };
        out.push((
            format!("{action}: `{text}`"),
            stage2.iter().find(reaches).map(|v| name(v)),
        ));
    }
    out
}
