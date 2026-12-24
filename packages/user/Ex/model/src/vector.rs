//! The shared test vectors (vectors/README.md): reading one, running it
//! through the model, writing its `expect` and `final` parts from the
//! model, and comparing a vector with what the model gives.

use crate::check::{check_invariants, check_state};
use crate::fault::{Fault, Faults};
use crate::ledger::{flags, terms, Address, Ledger, Token};
use crate::math::{Pair, Price, Ratio, ASK, BID, BUY};
use crate::model::*;
use serde_json::{json, Map, Value};

type R<T> = Result<T, String>;

fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

fn field<'a>(v: &'a Value, name: &str) -> R<&'a Value> {
    v.get(name).ok_or_else(|| format!("missing `{name}`"))
}

/// A u64 written as a decimal string (a bare number is read too).
fn big(v: &Value, name: &str) -> R<u64> {
    match field(v, name)? {
        Value::String(t) => t.parse().map_err(|_| format!("`{name}`: not a u64: {t}")),
        Value::Number(n) => n.as_u64().ok_or_else(|| format!("`{name}`: not a u64")),
        _ => Err(format!("`{name}`: not a number")),
    }
}

fn small<T: TryFrom<u64>>(v: &Value, name: &str) -> R<T> {
    field(v, name)?
        .as_u64()
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| format!("`{name}`: not a small number"))
}

/// An optional trailing text of an action: an absent key (the older caller) and `null` are
/// the empty text.
fn text_or_none(v: &Value, name: &str) -> R<String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(t)) => Ok(t.clone()),
        Some(_) => Err(format!("`{name}`: not text")),
    }
}

fn text<'a>(v: &'a Value, name: &str) -> R<&'a str> {
    field(v, name)?
        .as_str()
        .ok_or_else(|| format!("`{name}`: not text"))
}

fn ratio(v: &Value, name: &str) -> R<Ratio> {
    let r = field(v, name)?;
    Ok(Ratio {
        quote: big(r, "quote")?,
        base: big(r, "base")?,
    })
}

fn address(v: &Value, name: &str) -> R<Address> {
    Address::parse(text(v, name)?).ok_or_else(|| format!("`{name}`: not an address"))
}

/// The state before step 0.
pub fn setup(v: &Value) -> R<Model> {
    let mut ledger = Ledger::default();
    for t in field(v, "tokens")?.as_array().ok_or("tokens")? {
        let listable = t.get("listable").and_then(Value::as_bool).unwrap_or(true);
        let token = Token {
            precision: small(t, "precision")?,
            flags: t
                .get("flags")
                .and_then(Value::as_u64)
                .map_or(if listable { flags::LISTABLE } else { 0 }, |f| f as u8),
            may_proxy: t.get("mayProxy").and_then(Value::as_u64).unwrap_or(0) as u8,
            issuer: "issuer".into(),
            supply: 0,
            denies_ex: t.get("deniesEx").and_then(Value::as_bool).unwrap_or(false),
        };
        // A vector marked `modelOnly` may hold what Tokens would not create.
        if v.get("modelOnly").is_some() {
            ledger.tokens.insert(small(t, "id")?, token);
        } else {
            ledger.create(small(t, "id")?, token)?;
        }
    }
    for f in v
        .get("funds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (account, token) = (text(f, "account")?, small(f, "token")?);
        if f.get("spot").is_some() {
            ledger.accepted.insert(token);
            ledger.issue(&Address::spot(account), token, big(f, "spot")?, terms::SPOT)?;
            if f.get("frozen").and_then(Value::as_bool) == Some(true) {
                ledger
                    .rows
                    .get_mut(&(Address::spot(account), token))
                    .unwrap()
                    .frozen = true;
            }
        }
        if f.get("wallet").is_some() {
            ledger.issue(
                &Address::wallet(account),
                token,
                big(f, "wallet")?,
                terms::OWN,
            )?;
        }
    }
    let mut m = Model::new(ledger);
    if let Some(n) = v
        .get("config")
        .and_then(|c| c.get("max_levels"))
        .and_then(Value::as_u64)
    {
        m.max_levels = n as u32;
    }
    // The least take a vector plays at; none stated: the default.
    if let Some(n) = v.get("config").and_then(|c| c.get("min_take")) {
        m.min_take = match n {
            Value::String(t) => t.parse().map_err(|_| format!("config.min_take: {t}"))?,
            n => n.as_u64().ok_or("config.min_take: not a u64")?,
        };
    }
    // Stage 2 (vectors-2.md): `config.open`, `config.params`.
    crate::vector2::setup(v, &mut m)?;
    Ok(m)
}

pub fn action(name: &str, a: &Value) -> R<Action> {
    Ok(match name {
        "open" => Action::Open {
            token: small(a, "token")?,
        },
        "createMarket" => Action::CreateMarket {
            base: small(a, "base")?,
            quote: small(a, "quote")?,
            base_amount: big(a, "baseAmount")?,
            quote_amount: big(a, "quoteAmount")?,
            fee_ppm: small(a, "feePpm")?,
            base_name: text_or_none(a, "baseName")?,
            quote_name: text_or_none(a, "quoteName")?,
        },
        "enterPool" => Action::EnterPool {
            market: small(a, "market")?,
            base: big(a, "base")?,
            quote: big(a, "quote")?,
            at_least: big(a, "atLeast")?,
        },
        "inProportion" => Action::InProportion {
            market: small(a, "market")?,
            token: small(a, "token")?,
            amount: big(a, "amount")?,
        },
        "enterInProportion" => Action::EnterInProportion {
            market: small(a, "market")?,
            token: small(a, "token")?,
            amount: big(a, "amount")?,
            at_most: big(a, "atMost")?,
        },
        "exitPool" => {
            let least = field(a, "atLeast")?;
            Action::ExitPool {
                market: small(a, "market")?,
                shares: big(a, "shares")?,
                at_least: Pair {
                    base: big(least, "base")?,
                    quote: big(least, "quote")?,
                },
            }
        }
        "placeLimit" => {
            let o = field(a, "order")?;
            Action::PlaceLimit(OrderInput {
                market: small(o, "market")?,
                mode: small(o, "mode")?,
                side: small(o, "side")?,
                amount: big(o, "amount")?,
                limit: ratio(o, "limit")?,
                kind: small(o, "kind")?,
            })
        }
        "cancel" => Action::Cancel {
            order: big(a, "order")?,
        },
        "cancelAll" => Action::CancelAll {
            market: small(a, "market")?,
        },
        "claim" => Action::Claim {
            order: big(a, "order")?,
        },
        "take" => Action::Take {
            market: small(a, "market")?,
            mode: small(a, "mode")?,
            side: small(a, "side")?,
            amount: big(a, "amount")?,
            worst_price: ratio(a, "worstPrice")?,
            at_least: big(a, "atLeast")?,
        },
        "setMaxLevels" => Action::SetMaxLevels { n: small(a, "n")? },
        "setMinTake" => Action::SetMinTake { n: big(a, "n")? },
        "toMargin" => Action::ToMargin {
            market: small(a, "market")?,
            token: small(a, "token")?,
            amount: big(a, "amount")?,
        },
        "toSpot" => Action::ToSpot {
            market: small(a, "market")?,
            token: small(a, "token")?,
            amount: big(a, "amount")?,
        },
        "withdrawMargin" => Action::WithdrawMargin {
            market: small(a, "market")?,
            token: small(a, "token")?,
            amount: big(a, "amount")?,
        },
        "tokens.transfer" => Action::TokensTransfer {
            token: small(a, "token")?,
            from: address(a, "from")?,
            to: address(a, "to")?,
            amount: big(a, "amount")?,
        },
        "tokens.setReject" => Action::TokensSetReject {
            token: small(a, "token")?,
            on: field(a, "on")?.as_bool().ok_or("`on`")?,
        },
        other => {
            return crate::vector2::action(other, a)?
                .ok_or_else(|| format!("unknown action `{other}`"))
        }
    })
}

/// The inverse of `action`: an action as a step's `action` and `args`.
pub fn action_json(a: &Action) -> (&'static str, Value) {
    let ratio = |r: &Ratio| json!({ "quote": s(r.quote), "base": s(r.base) });
    match a {
        Action::Open { token } => ("open", json!({ "token": token })),
        Action::CreateMarket {
            base,
            quote,
            base_amount,
            quote_amount,
            fee_ppm,
            base_name,
            quote_name,
        } => {
            let mut args = json!({ "base": base, "quote": quote, "baseAmount": s(base_amount), "quoteAmount": s(quote_amount), "feePpm": fee_ppm });
            // A name not given is a key not written (the older caller's form).
            for (key, name) in [("baseName", base_name), ("quoteName", quote_name)] {
                if !name.is_empty() {
                    args[key] = json!(name);
                }
            }
            ("createMarket", args)
        }
        Action::EnterPool {
            market,
            base,
            quote,
            at_least,
        } => (
            "enterPool",
            json!({ "market": market, "base": s(base), "quote": s(quote), "atLeast": s(at_least) }),
        ),
        Action::InProportion {
            market,
            token,
            amount,
        } => (
            "inProportion",
            json!({ "market": market, "token": token, "amount": s(amount) }),
        ),
        Action::EnterInProportion {
            market,
            token,
            amount,
            at_most,
        } => (
            "enterInProportion",
            json!({ "market": market, "token": token, "amount": s(amount), "atMost": s(at_most) }),
        ),
        Action::ExitPool {
            market,
            shares,
            at_least,
        } => (
            "exitPool",
            json!({ "market": market, "shares": s(shares), "atLeast": pair(*at_least) }),
        ),
        Action::PlaceLimit(o) => (
            "placeLimit",
            json!({ "order": { "market": o.market, "mode": o.mode, "side": o.side, "amount": s(o.amount), "limit": ratio(&o.limit), "kind": o.kind } }),
        ),
        Action::Cancel { order } => ("cancel", json!({ "order": s(order) })),
        Action::CancelAll { market } => ("cancelAll", json!({ "market": market })),
        Action::Claim { order } => ("claim", json!({ "order": s(order) })),
        Action::Take {
            market,
            mode,
            side,
            amount,
            worst_price,
            at_least,
        } => (
            "take",
            json!({ "market": market, "mode": mode, "side": side, "amount": s(amount), "worstPrice": ratio(worst_price), "atLeast": s(at_least) }),
        ),
        Action::SetMaxLevels { n } => ("setMaxLevels", json!({ "n": n })),
        Action::SetMinTake { n } => ("setMinTake", json!({ "n": s(n) })),
        Action::ToMargin {
            market,
            token,
            amount,
        } => (
            "toMargin",
            json!({ "market": market, "token": token, "amount": s(amount) }),
        ),
        Action::ToSpot {
            market,
            token,
            amount,
        } => (
            "toSpot",
            json!({ "market": market, "token": token, "amount": s(amount) }),
        ),
        Action::WithdrawMargin {
            market,
            token,
            amount,
        } => (
            "withdrawMargin",
            json!({ "market": market, "token": token, "amount": s(amount) }),
        ),
        Action::TokensTransfer {
            token,
            from,
            to,
            amount,
        } => (
            "tokens.transfer",
            json!({ "token": token, "from": from.to_string(), "to": to.to_string(), "amount": s(amount) }),
        ),
        Action::TokensSetReject { token, on } => {
            ("tokens.setReject", json!({ "token": token, "on": on }))
        }
        Action::Two(a) => crate::vector2::action_json(a),
    }
}

fn pair(p: Pair) -> Value {
    json!({ "base": s(p.base), "quote": s(p.quote) })
}

fn price(p: Price) -> Value {
    json!({ "m": p.m, "x": p.x })
}

fn answer(a: &Answer) -> Value {
    match a {
        Answer::None => Value::Null,
        Answer::Number(n) => json!(n),
        Answer::CancelAll(c) => json!({ "cancelled": c.cancelled, "more": c.more }),
        Answer::Amount(v) => s(v),
        Answer::Take(t) => {
            json!({ "base": s(t.base), "quote": s(t.quote), "fee": s(t.fee), "levels": t.levels })
        }
        Answer::Place(p) => {
            json!({ "order": s(p.order), "base": s(p.base), "quote": s(p.quote), "fee": s(p.fee), "restsAt": p.rests_at.map(price), "rested": s(p.rested), "returned": s(p.returned) })
        }
        Answer::Enter(e) => {
            json!({ "shares": s(e.shares), "sold": pair(e.sold), "bought": pair(e.bought), "fee": s(e.fee), "paidIn": pair(e.paid_in), "returned": pair(e.returned), "levels": e.levels })
        }
    }
}

pub fn data(d: &Data) -> Value {
    let mut o = Map::new();
    o.insert("v".into(), json!(1));
    o.insert("w".into(), json!(d.w));
    o.insert("mk".into(), json!(d.mk));
    if let Some(side) = d.s {
        o.insert("s".into(), json!(side));
    }
    if let Some(p) = d.price {
        o.insert("m".into(), json!(p.m));
        o.insert("x".into(), json!(p.x));
    }
    for (name, v) in [("o", d.o), ("b", d.b), ("q", d.q), ("f", d.f), ("t", d.t)] {
        if let Some(v) = v {
            o.insert(name.into(), s(v));
        }
    }
    Value::Object(o)
}

fn transfer(t: &Transfer) -> Value {
    json!({ "token": t.token, "from": t.from.to_string(), "to": t.to.to_string(), "amount": s(t.amount), "memo": t.memo, "data": data(&t.data) })
}

fn event(e: &Event) -> Value {
    let (name, fields) = match e {
        Event::MarketCreated {
            market,
            base,
            quote,
            fee_ppm,
            share_token,
            base_precision,
            side_pool_of,
            quote_precision,
            base_name,
            quote_name,
        } => (
            "marketCreated",
            json!([
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
                quote_precision,
                base_name,
                quote_name
            ]),
        ),
        Event::ConfigChanged {
            max_levels,
            min_take,
        } => ("configChanged", json!([max_levels, s(min_take)])),
        Event::PoolChanged {
            market,
            x,
            y,
            t,
            fx,
            fy,
            time,
        } => (
            "poolChanged",
            json!([market, s(x), s(y), s(t), s(fx), s(fy), time]),
        ),
        Event::LevelChanged {
            market,
            side,
            m,
            x,
            generation,
            r,
            s: shares,
            acc,
            open,
            due,
            n,
        } => (
            "levelChanged",
            json!([
                market,
                side,
                m,
                x,
                generation,
                s(r),
                s(shares),
                s(acc),
                open,
                s(due),
                n
            ]),
        ),
        Event::OrderChanged {
            account,
            order,
            market,
            side,
            m,
            x,
            generation,
            s: shares,
            acc0,
            kind,
            open,
        } => (
            "orderChanged",
            json!([
                account,
                s(order),
                market,
                side,
                m,
                x,
                generation,
                s(shares),
                s(acc0),
                kind,
                open
            ]),
        ),
        Event::Traded {
            market,
            side,
            base,
            quote,
            fee,
            pool_base,
            levels,
            px,
            time,
            seq,
        } => (
            "traded",
            json!([market, side, s(base), s(quote), s(fee), s(pool_base), levels, { "m": px.m, "x": px.x }, time, s(seq)]),
        ),
    };
    json!({ "name": name, "fields": fields })
}

/// `stage2`: the vector states `config.open` (vectors-2.md): events 8 to 17
/// are merged into the fixed order and a take's result has its new fields.
fn expect(r: &Result<Outcome, String>, stage2: bool) -> Value {
    match r {
        Err(text) => json!({ "refused": text }),
        Ok(out) => {
            let mut result = answer(&out.result);
            let events = if stage2 {
                crate::vector2::take_more(out, &mut result);
                crate::vector2::lent_more(out, &mut result);
                crate::vector2::events(out, event)
            } else {
                out.events.iter().map(event).collect::<Vec<_>>()
            };
            json!({
                "refused": null,
                "result": result,
                "transfers": out.transfers.iter().map(transfer).collect::<Vec<_>>(),
                "events": events,
            })
        }
    }
}

fn side_name(side: u8) -> &'static str {
    if side == BUY {
        "BUY"
    } else {
        "SELL"
    }
}

/// The rows of Tokens and the answers of the queries a driver compares at the end.
/// `stage2`: the file is a stage 2 vector, whose `me.orders` query asks an
/// order's `mode` too (SPOT or MARGIN, after `kind`).
pub fn finals(m: &Model, stage2: bool) -> Value {
    let rows: Vec<Value> = m
        .ledger
        .rows
        .iter()
        .filter(|((a, _), r)| !(a.kind == 0 && r.amount == 0))
        .map(|((a, token), r)| json!({ "address": a.to_string(), "token": token, "amount": s(r.amount), "terms": r.terms }))
        .collect();
    let mut queries = vec![];
    for (id, mk) in &m.markets {
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ pool {{ base quote feeBase feeQuote shares product }} }} }}"),
            "answer": { "public": { "market": { "pool": { "base": s(mk.x), "quote": s(mk.y), "feeBase": s(mk.fx), "feeQuote": s(mk.fy), "shares": s(mk.t), "product": s(mk.k) } } } }
        }));
        // Point (e): the short names, asked of a market that was given one (the files of
        // markets without names stay as they were).
        if !(mk.base_name.is_empty() && mk.quote_name.is_empty()) {
            queries.push(json!({
                "query": format!("public {{ market(id: {id}) {{ baseName quoteName }} }}"),
                "answer": { "public": { "market": { "baseName": mk.base_name, "quoteName": mk.quote_name } } }
            }));
        }
        // What the index service answers (one block late on a chain): list 12.
        queries.push(json!({
            "query": format!("public {{ market(id: {id}) {{ last {{ m x }} }} }}"),
            "answer": { "public": { "market": { "last": mk.last.map(|l| json!({ "m": l.m, "x": l.x })) } } }
        }));
        for side in [BID, ASK] {
            let mut nodes: Vec<Value> = m
                .levels
                .range((*id, side, 0)..=(*id, side, u32::MAX))
                .filter_map(|(k, l)| l.open().map(|g| (k, g, &l.gens[&g])))
                .filter(|(_, _, g)| g.r > 0)
                .map(|(k, g, gen)| json!({ "node": { "side": side_name(side), "price": price(Price::from_rank(k.2)), "generation": g, "remaining": s(gen.r), "shares": s(gen.s), "acc": s(gen.acc) } }))
                .collect();
            if side == BID {
                nodes.reverse();
            }
            if !nodes.is_empty() {
                queries.push(json!({
                    "query": format!("public {{ book(market: {id}, side: {}) {{ edges {{ node {{ side price {{ m x }} generation remaining shares acc }} }} }} }}", side_name(side)),
                    "answer": { "public": { "book": { "edges": nodes } } }
                }));
            }
        }
        let mut summed = [0u128; 2];
        for (key, level) in m.levels.range((*id, 0, 0)..=(*id, 1, u32::MAX)) {
            summed[key.1 as usize] += level.gens.values().map(|g| g.due as u128).sum::<u128>();
        }
        let held = [
            m.ledger.balance(&Address::paid(*id), mk.base),
            m.ledger.balance(&Address::paid(*id), mk.quote),
        ];
        queries.push(json!({
            "query": format!("public {{ audit(market: {id}) {{ summed {{ base quote }} unclaimed {{ base quote }} held {{ base quote }} complete }} }}"),
            "answer": { "public": { "audit": {
                "summed": { "base": s(summed[0]), "quote": s(summed[1]) },
                "unclaimed": { "base": s(mk.unclaimed[0]), "quote": s(mk.unclaimed[1]) },
                "held": { "base": s(held[0]), "quote": s(held[1]) },
                "complete": true } } }
        }));
    }
    let owners: std::collections::BTreeSet<&String> = m.orders.values().map(|o| &o.owner).collect();
    for owner in owners {
        let nodes: Vec<Value> = m
            .orders
            .iter()
            .filter(|(_, o)| &o.owner == owner)
            .map(|(id, o)| {
                // SHOWN = PAID: `claimable` is what a claim pays the order.
                let (remaining, _) = m.order_figures(*id).unwrap();
                let claimable = m.order_pays(*id);
                let open = m.levels[&(o.market, o.side, o.price.rank())].gens[&o.g].open;
                // `kind` is the kind AS PLACED, whatever number the row keeps for a
                // margin order; the mode is said apart.
                let (kind, margin) = crate::margin::placed_kind(o.kind);
                let f = m.faults;
                // PLANTED (MgFinalKindOfRow): the row's own number, anything but 0 POST_ONLY.
                // PLANTED (MgFinalKindStandard): every margin order STANDARD.
                let kind = if f.has(Fault::MgFinalKindOfRow) {
                    o.kind
                } else if f.has(Fault::MgFinalKindStandard) && margin {
                    0
                } else {
                    kind
                };
                // PLANTED (MgFinalModeSpot): SPOT, whatever the order.
                let margin = margin && !f.has(Fault::MgFinalModeSpot);
                let mut node = Map::new();
                node.insert("id".into(), s(id));
                node.insert("market".into(), json!(o.market));
                node.insert("side".into(), json!(side_name(o.side)));
                node.insert(
                    "kind".into(),
                    json!(if kind == 0 { "STANDARD" } else { "POST_ONLY" }),
                );
                if stage2 {
                    node.insert("mode".into(), json!(if margin { "MARGIN" } else { "SPOT" }));
                }
                node.insert("price".into(), price(o.price));
                node.insert("generation".into(), json!(o.g));
                node.insert("shares".into(), s(o.s));
                node.insert("acc0".into(), s(o.acc0));
                node.insert("remaining".into(), s(remaining));
                node.insert("claimable".into(), s(claimable.unwrap_or(u64::MAX)));
                if stage2 {
                    node.insert("unpaid".into(), s(o.unpaid));
                }
                node.insert("open".into(), json!(open));
                json!({ "node": node })
            })
            .collect();
        let (mode, unpaid) = if stage2 {
            (" mode", " unpaid")
        } else {
            ("", "")
        };
        queries.push(json!({
            "query": format!("me(user: \"{owner}\") {{ orders {{ edges {{ node {{ id market side kind{mode} price {{ m x }} generation shares acc0 remaining claimable{unpaid} open }} }} }} }}"),
            "answer": { "me": { "orders": { "edges": nodes } } }
        }));
    }
    json!({ "rows": rows, "queries": queries })
}

/// What went wrong running a vector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The file itself cannot be read as a vector.
    Format(String),
    /// An invariant broke at a step.
    Invariant(usize, String),
    /// The model gives something else than the vector expects.
    Differs(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trouble::Format(t) => write!(f, "format: {t}"),
            Trouble::Invariant(i, t) => write!(f, "step {i}: invariant: {t}"),
            Trouble::Differs(t) => write!(f, "differs at {t}"),
        }
    }
}

/// Runs a vector's steps through the model and answers the vector with its
/// `expect` and `final` parts as the model gives them (the writer). The
/// invariants are checked after every step.
pub fn write(v: &Value, faults: Faults) -> Result<Value, Trouble> {
    write_as(v, faults, true)
}

/// `write` without the invariants: what the model answers, whatever it is.
/// For a trace that was FOUND to break something (the stress driver): the
/// file then states what the model did, for the report.
pub fn write_unchecked(v: &Value, faults: Faults) -> Result<Value, Trouble> {
    write_as(v, faults, false)
}

fn write_as(v: &Value, faults: Faults, checked: bool) -> Result<Value, Trouble> {
    let fmt = Trouble::Format;
    let mut m = setup(v).map_err(fmt)?;
    if checked {
        check_state(&m).map_err(|t| Trouble::Invariant(0, t))?;
    }
    m.faults = faults;
    let mut out = v.clone();
    let mut clock = 0u32;
    let stage2 = crate::vector2::is_stage2(v);
    let (mut block, mut block_time) = (0u32, None);
    let steps = field(v, "steps")
        .map_err(fmt)?
        .as_array()
        .ok_or(fmt("steps".into()))?;
    for (i, step) in steps.iter().enumerate() {
        let at = |t: String| Trouble::Format(format!("step {i}: {t}"));
        let time: u32 = small(step, "time").map_err(at)?;
        if time < clock {
            return Err(at("time goes back".into()));
        }
        clock = time;
        let sender = text(step, "sender").map_err(at)?;
        let act = action(
            text(step, "action").map_err(at)?,
            field(step, "args").map_err(at)?,
        )
        .map_err(at)?;
        // One block a step: block numbers are the step's place, from 1. In a
        // stage 2 vector two steps with one `time` are one block.
        if block_time != Some(time) || !stage2 {
            block = if stage2 { block + 1 } else { i as u32 + 1 };
            block_time = Some(time);
        }
        m.at_block(block);
        let r = m.step(time, sender, &act);
        let r = match r {
            Ok((next, outcome)) => {
                if checked {
                    check_invariants(&m, sender, &act, &next, &outcome)
                        .map_err(|t| Trouble::Invariant(i, t))?;
                }
                m = next;
                Ok(outcome)
            }
            Err(text) => Err(text),
        };
        out["steps"][i]["expect"] = expect(&r, stage2);
    }
    out["final"] = finals(&m, stage2);
    if stage2 {
        let mut more = vec![];
        crate::vector2::finals(&m, &mut more);
        out["final"]["queries"]
            .as_array_mut()
            .expect("queries")
            .extend(more);
    }
    Ok(out)
}

/// The first place two values differ.
pub fn difference(want: &Value, got: &Value, path: &str) -> Option<String> {
    match (want, got) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in a {
                match b.get(k) {
                    Some(y) => {
                        if let Some(d) = difference(x, y, &format!("{path}.{k}")) {
                            return Some(d);
                        }
                    }
                    None => return Some(format!("{path}.{k}: expected {x}, the model has none")),
                }
            }
            b.keys()
                .find(|k| !a.contains_key(*k))
                .map(|k| format!("{path}.{k}: not expected, the model has {}", b[k]))
        }
        (Value::Array(a), Value::Array(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(d) = difference(x, y, &format!("{path}[{i}]")) {
                    return Some(d);
                }
            }
            (a.len() != b.len()).then(|| {
                format!(
                    "{path}: expected {} entries, the model has {}",
                    a.len(),
                    b.len()
                )
            })
        }
        _ => (want != got).then(|| format!("{path}: expected {want}, the model has {got}")),
    }
}

/// Runs a vector and compares refusals, results, transfers, events, final
/// rows and query answers with what it states (the runner).
pub fn check(v: &Value, faults: Faults) -> Result<(), Trouble> {
    let got = write(v, faults)?;
    match difference(v, &got, "") {
        Some(d) => Err(Trouble::Differs(d)),
        None => Ok(()),
    }
}

/// A vector as the text of its file.
pub fn to_text(v: &Value) -> String {
    let mut t = String::new();
    pretty(v, 0, &mut t);
    t.push('\n');
    t
}

fn line(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                line(x, out);
            }
            out.push(']');
        }
        Value::Object(o) if o.is_empty() => out.push_str("{}"),
        Value::Object(o) => {
            out.push_str("{ ");
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&serde_json::to_string(k).unwrap());
                out.push_str(": ");
                line(x, out);
            }
            out.push_str(" }");
        }
        _ => out.push_str(&serde_json::to_string(v).unwrap()),
    }
}

/// Objects and arrays of scalars on one line, the rest indented: a step
/// reads as a few lines.
fn pretty(v: &Value, depth: usize, out: &mut String) {
    let flat = |v: &Value| match v {
        Value::Array(a) => a.iter().all(|x| !x.is_array() && !x.is_object()),
        Value::Object(o) => {
            o.values().all(|x| {
                !x.is_array()
                    && (!x.is_object()
                        || x.as_object()
                            .unwrap()
                            .values()
                            .all(|y| !y.is_array() && !y.is_object()))
            }) && v.to_string().len() < 400
        }
        _ => true,
    };
    if flat(v) {
        line(v, out);
        return;
    }
    let pad = "  ".repeat(depth + 1);
    match v {
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad);
                pretty(x, depth + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&"  ".repeat(depth));
            out.push(']');
        }
        Value::Object(o) => {
            out.push_str("{\n");
            for (i, (k, x)) in o.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(&serde_json::to_string(k).unwrap());
                out.push_str(": ");
                pretty(x, depth + 1, out);
                out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
            }
            out.push_str(&"  ".repeat(depth));
            out.push('}');
        }
        _ => unreachable!(),
    }
}

/// Every refusal text of actions.md section 3, rule 4b's own (`not this
/// market's token`: the text stage 2's margin actions refuse with) and rule
/// 4c's own (`too much`: the other token's amount is over `atMost`).
pub const TEXTS: &[&str] = &[
    "no market",
    "no token",
    "no order",
    "not owner",
    "same token",
    "token not listable",
    "token frozen",
    "bad fee",
    "bad name",
    "market exists",
    "pool too small",
    "margin not open",
    "bad side",
    "bad kind",
    "bad price",
    "bad number",
    "zero amount",
    "order too small",
    "would cross",
    "insufficient funds",
    "insufficient shares",
    "too few shares",
    "too little",
    "filled too little",
    "nothing done",
    "overflow",
    "not this market's token",
    "too much",
];

/// Every rule of actions.md a vector must name in its `rules`, and 4b and
/// 4c (the read `inProportion` and the entry `enterInProportion`, which
/// this tree numbers). (`fault: paid`, `fault: due` and 4c's `fault: leg`
/// cannot be reached by actions: E4, rule 8's test and 4c's promise are
/// held by tests of the crate that plant a fault.)
pub const RULES: &[&str] = &[
    "T0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "S1", "E2", "E4", "E5", "E6", "I1", "I2", "I3",
    "I4", "I5", "I6", "0", "1", "2", "3", "4", "4b", "4c", "5", "6", "7", "7b", "8", "9", "11",
    "11b", "12", "M",
];

/// The rules and refusal texts no vector of the set covers.
pub fn uncovered(all: &[Value]) -> Vec<String> {
    let mut missing = vec![];
    for rule in RULES {
        if !all.iter().any(|v| {
            v["rules"]
                .as_array()
                .is_some_and(|r| r.iter().any(|x| x.as_str() == Some(rule)))
        }) {
            missing.push(format!("rule {rule}"));
        }
    }
    for text in TEXTS {
        if !all.iter().any(|v| {
            v["steps"].as_array().is_some_and(|s| {
                s.iter()
                    .any(|x| x["expect"]["refused"].as_str() == Some(text))
            })
        }) {
            missing.push(format!("text `{text}`"));
        }
    }
    // Stage 2: the rules and refusals of the sub-stages built.
    missing.extend(
        crate::vector2::coverage(all)
            .into_iter()
            .filter(|(_, by)| by.is_none())
            .map(|(what, _)| format!("stage 2: {what}")),
    );
    missing
}
