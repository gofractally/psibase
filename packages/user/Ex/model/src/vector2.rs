//! vectors-2.md: what stage 2 adds to the vector format, and its coverage
//! lists. A vector whose `config` has `open` is a STAGE 2 vector: its
//! `expect` carries events 8 to 17 merged into the fixed order, a take's
//! result carries `stopped`, two steps with one `time` are one block, and
//! `final.queries` gains the stage 2 answers. A vector without it is a stage
//! 1 vector and reads exactly as stage 1 wrote it (a stage 2 build plays it
//! with every part closed and ignores what stage 2 adds).

use crate::cover::CoverEvent;
use crate::ledger::EX;
use crate::margin::MarginEvent;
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
        o.insert(name.into(), json!(v));
    }
    Value::Object(o)
}

/// Reads the fields an object states over `from`. `whole`: every field must be there.
pub fn params(v: &Value, from: MarginParams, whole: bool) -> R<MarginParams> {
    let o = v.as_object().ok_or("`params`: not an object")?;
    let mut p = from;
    for (name, x) in o {
        let n = x.as_u64().ok_or(format!("`params.{name}`: not a number"))?;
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

/// `config.params` and `config.open`: the
/// driver sends `setParams(0, ..)` and `setOpen(..)` as `ex` before step 0.
pub fn setup(v: &Value, m: &mut Model) -> R<()> {
    let Some(c) = v.get("config") else {
        return Ok(());
    };
    if let Some(p) = c.get("params") {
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

/// The actions actions-2.md adds that this build has; `None`: not one of them.
pub fn action(name: &str, a: &Value) -> R<Option<Action>> {
    let market = || small(a, "market");
    Ok(Some(Action::Two(match name {
        "claimExit" => Action2::ClaimExit { market: market()? },
        "cancelExit" => Action2::CancelExit { market: market()? },
        "poke" => Action2::Poke { market: market()? },
        "setOpen" => Action2::SetOpen {
            bits: small(a, "bits")?,
        },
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
        Action2::ClaimExit { market }
        | Action2::CancelExit { market }
        | Action2::Poke { market } => {
            json!({ "market": market })
        }
        Action2::SetOpen { bits } => json!({ "bits": bits }),
        Action2::SetParams { market, params } => {
            json!({ "market": market, "params": params_json(params) })
        }
    };
    (a.name(), args)
}

pub fn event2(e: &Event2) -> Value {
    let (name, fields) = match e {
        Event2::ClockChanged {
            market,
            slow,
            time,
            variance,
            sample,
            sum,
        } => (
            "clockChanged",
            json!([market, s(slow), time, s(variance), s(sample), s(sum)]),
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
        Event2::ParamsChanged { market, params } => {
            ("paramsChanged", json!([market, params_json(params)]))
        }
        Event2::SurchargeChanged {
            market,
            base,
            quote,
        } => ("surchargeChanged", json!([market, s(base), s(quote)])),
        Event2::OpenChanged { open, built } => ("openChanged", json!([open, built])),
        Event2::Margin(MarginEvent::PositionChanged {
            account,
            market,
            held,
            token,
            units,
            step,
            principal,
            cost,
            ratio,
        }) => (
            "positionChanged",
            json!([
                account,
                market,
                [s(held[0]), s(held[1])],
                token,
                s(units),
                step,
                s(principal),
                s(cost),
                s(ratio)
            ]),
        ),
        Event2::Cover(CoverEvent::ChaseChanged {
            market,
            token,
            top,
            low,
            since,
        }) => (
            "chaseChanged",
            json!([market, token, s(top), s(low), since]),
        ),
        Event2::Cover(CoverEvent::CoverMade {
            market,
            token,
            cause,
            time,
            bought,
            sold,
            fee,
            charge,
            from_pool,
            crossed,
            part_ppm,
            accounts,
            seq,
        }) => (
            "coverMade",
            json!([
                market,
                token,
                cause,
                time,
                s(bought),
                s(sold),
                s(fee),
                s(charge),
                s(from_pool),
                s(crossed),
                part_ppm,
                accounts,
                s(seq)
            ]),
        ),
        Event2::Cover(CoverEvent::Covered {
            account,
            market,
            token,
            sold,
            repaid,
            charge,
            covers,
            time,
            seq,
        }) => (
            "covered",
            json!([
                account,
                market,
                token,
                s(sold),
                s(repaid),
                s(charge),
                covers,
                time,
                s(seq)
            ]),
        ),
        Event2::Cover(CoverEvent::OrderUnpaid {
            account,
            order,
            market,
            unpaid,
        }) => ("orderUnpaid", json!([account, s(order), market, s(unpaid)])),
        Event2::Margin(MarginEvent::DebtChanged {
            market,
            token,
            sd,
            shares,
            rate,
            rate_time,
            time,
            earned,
            residual,
            steps,
        }) => (
            "debtChanged",
            json!([
                market,
                token,
                s(sd),
                s(shares),
                s(rate),
                rate_time,
                time,
                s(earned),
                s(residual),
                steps
            ]),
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
    all.extend(out.more.events.iter().map(|e| (e.place(), event2(e))));
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, v)| v).collect()
}

/// What a take's result gains.
pub fn take_more(out: &Outcome, result: &mut Value) {
    if let (Some(t), Some(o)) = (out.more.take, result.as_object_mut()) {
        o.insert("stopped".into(), json!(t.stopped));
        o.insert("surcharge".into(), s(t.surcharge));
    }
}

/// What the result of a margin `take` or `placeLimit` gains (margin, part 2).
pub fn lent_more(out: &Outcome, result: &mut Value) {
    if let (Some(l), Some(o)) = (out.more.lent, result.as_object_mut()) {
        o.insert("borrowed".into(), s(l.borrowed));
        o.insert("repaid".into(), s(l.repaid));
    }
    // Margin, part 3: how many covers a `take` or a `placeLimit` made before its own
    // effect, in any mode; left out where it made none.
    let trade = matches!(
        out.result,
        crate::model::Answer::Take(_) | crate::model::Answer::Place(_)
    );
    if let (Some(c), Some(o), true) = (out.more.covers, result.as_object_mut(), trade) {
        if c.covers > 0 {
            o.insert("covers".into(), json!(c.covers));
        }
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
    if st.defaults != MarginParams::default() {
        queries.push(json!({ "query": format!("public {{ config {{ defaults {{ {} }} }} }}", names(&st.defaults)), "answer": { "public": { "config": { "defaults": params_json(&st.defaults) } } } }));
    }
    for (id, m2) in &st.markets {
        let mk = &m.markets[id];
        if m2.params != MarginParams::default() {
            queries.push(json!({ "query": format!("public {{ market(id: {id}) {{ params {{ {} }} }} }}", names(&m2.params)), "answer": { "public": { "market": { "params": params_json(&m2.params) } } } }));
        }
        let limits = st.limits(*id, mk.k);
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ clock {{ time slow variance sample sum deviation sellLimit buyLimit }} }} }}"),
            "answer": { "public": { "market": { "clock": { "time": m2.time, "slow": s(m2.slow), "variance": s(m2.dev.variance), "sample": s(m2.dev.sample), "sum": s(m2.dev.sum), "deviation": s(m2.dev.one(m2.params.deviation_floor_ppm)), "sellLimit": s(limits[0]), "buyLimit": s(limits[1]) } } } }
        }));
        let chase: Vec<Value> = crate::cover::chase_rows(m, *id)
            .iter()
            .map(|(token, c)| json!({ "token": token, "top": s(c.top), "low": s(c.low), "since": c.since }))
            .collect();
        if !chase.is_empty() {
            queries.push(json!({
                "query": format!("public {{ market(id: {id}) {{ chase {{ token top low since }} }} }}"),
                "answer": { "public": { "market": { "chase": chase } } }
            }));
        }
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ surchargePot {{ base quote }} }} }}"),
            "answer": { "public": { "market": { "surchargePot": { "base": s(mk.sx), "quote": s(mk.sy) } } } }
        }));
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

/// The rule names of actions-2.md that the sub-stages built (2b, 2f and
/// rules 19, 20, 21) hold: each must be in the `rules` of a stage 2 vector.
pub const RULES2: &[&str] = &[
    "P", "C1", "C2", "C5", "4n", "9b", "18", "18s", "18b", "18c", "19", "20", "21", "I1'", "I5'",
    "I12", "I13", "I14",
    // Margin, part 2: the seven points of the design (CONTRACT-NOTES.md, 20 Dec): custody,
    // one position, the implicit loan, filing, the 1.25, orders, interest and the rate.
    "MG1", "MG2", "MG3", "MG4", "MG5", "MG6", "MG7",
    // Margin, part 3, forced covers: when a cover is made, how much (the least part and
    // the exact collateral a unit written), the charge, the whole cover and the crossing,
    // filing meets a written ratio.
    "CV1", "CV2", "CV3", "CV4", "CV5",
    // Margin, part 3, no chase: the row a cover writes; what a trade back pays while it
    // stands.
    "NC1", "NC2",
];

/// Every refusal of an action of these sub-stages, as (action, text): each
/// must be the refusal of a step of a stage 2 vector.
pub const REFUSALS2: &[(&str, &str)] = &[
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
    (
        "placeLimit",
        "not on the grid at this distance from the average",
    ),
    ("setOpen", "not owner"),
    ("setOpen", "not built"),
    ("setOpen", "missing part"),
    ("setParams", "not owner"),
    ("setParams", "no market"),
    ("setParams", "bad params"),
    ("toMargin", "not this market's token"),
    ("toSpot", "insufficient funds"),
    ("toSpot", "collateral in use"),
    ("take", "borrow too small"),
    ("take", "under the opening margin"),
    ("take", "over the debt limit"),
    ("take", "step full"),
    // (A refusal with a figure: the text up to the colon.)
    ("take", "needs more collateral:"),
    ("placeLimit", "owes the other token"),
    ("placeLimit", "collateral in use"),
    ("placeLimit", "under the maintenance margin"),
    // Covers by the group's record: the refusals at the most one action may collect.
    ("take", crate::cover::text::TOO_LARGE),
    ("take", crate::cover::text::COLLECTING),
];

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
                        "exitPool" => {
                            named == "exitPool"
                                && v["config"]["open"].as_u64().is_some_and(|o| o & 32 != 0)
                        }
                        other => named == other,
                    };
                    let said = x["expect"]["refused"].as_str();
                    is && if text.ends_with(':') {
                        said.is_some_and(|t| t.starts_with(text))
                    } else {
                        said == Some(text)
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
