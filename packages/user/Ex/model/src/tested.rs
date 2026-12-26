//! THE TESTED MODEL'S OWN ANSWERS (`vectors/tested/*.tvec.json`, form
//! "tested 1") run through this model, every figure compared to the atom.
//!
//! The files are written by the judge of the stage 2 model from the tested
//! model (the reference of the exchange's arithmetic) and are never edited
//! here. A file's head and steps are a stage 1 vector's word for word; in
//! place of `expect` each step has `tested`: every account's balances and
//! shares, the pool (with `product`, the product it is priced from), the
//! orders still resting and the step's own answer.
//!
//! As the files say: the tested model pays a maker when his order is
//! filled, so every open order is claimed after a take before balances are
//! compared; orders are numbered from 1 as they are placed. A file that
//! names `extended` keys carries what stage 1 does not have (a surcharge, a
//! speed limit, a clock), and so does one that sets a configuration figure
//! stage 1 does not have: it is REFUSED, never run in part.
//!
//! (The same files through the service on a test chain:
//! `tests/src/tested.rs`.)

use crate::fault::Faults;
use crate::ledger::Address;
use crate::math::{Pair, BUY};
use crate::model::{Action, Answer, Event, Model, Outcome};
use crate::vector;
use serde_json::Value;

type R<T> = Result<T, String>;

/// The configuration figures stage 1 has: a file that sets another is of
/// a later stage.
const CONFIG: [&str; 1] = ["max_levels"];

/// The form this driver reads, and nothing beyond it.
pub fn readable(v: &Value) -> R<()> {
    if v.get("form").and_then(Value::as_str) != Some("tested 1") {
        return Err("not of the form \"tested 1\"".into());
    }
    if v.get("extended").is_some() {
        return Err(
            "the vector carries `extended` keys (stage 2: surcharge, limit, clock): not run".into(),
        );
    }
    if let Some(config) = v.get("config") {
        let config = config.as_object().ok_or("`config` is not an object")?;
        if let Some(key) = config.keys().find(|k| !CONFIG.contains(&k.as_str())) {
            return Err(format!(
                "the vector sets `config.{key}`, which stage 1 does not have: not run"
            ));
        }
    }
    Ok(())
}

fn num(v: &Value, name: &str) -> R<u128> {
    v.get(name)
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .ok_or(format!("`{name}` is not a number in {v}"))
}

fn same(what: &str, ours: u128, tested: u128) -> R<()> {
    if ours == tested {
        Ok(())
    } else {
        Err(format!("{what}: ours {ours}, tested {tested}"))
    }
}

/// What a take moved through the pool and through the orders, from its
/// own transfers: `(pool, orders)`, each base and quote.
pub fn parts(mk: u32, buy: bool, base: u64, quote: u64, out: &Outcome) -> (Pair, Pair) {
    let pool_base = out
        .events
        .iter()
        .find_map(|e| match e {
            Event::Traded { pool_base, .. } => Some(*pool_base),
            _ => None,
        })
        .unwrap_or(0);
    // What reached the makers is what went into PAID (in the token the
    // taker hands over).
    let to_paid: u64 = out
        .transfers
        .iter()
        .filter(|t| t.to == Address::paid(mk))
        .map(|t| t.amount)
        .sum();
    let orders = if buy {
        Pair {
            base: base - pool_base,
            quote: to_paid,
        }
    } else {
        Pair {
            base: to_paid,
            quote: 0,
        }
    };
    let pool_quote = if buy {
        quote - orders.quote
    } else {
        // The pool's own delivery of quote to the seller: the rest came
        // from the levels' rows.
        out.transfers
            .iter()
            .filter(|t| t.from == Address::pool(mk) && t.to != Address::paid(mk))
            .map(|t| t.amount)
            .sum()
    };
    let orders = Pair {
        base: orders.base,
        quote: if buy {
            orders.quote
        } else {
            quote - pool_quote
        },
    };
    (
        Pair {
            base: pool_base,
            quote: pool_quote,
        },
        orders,
    )
}

/// The step's own answer against `tested`.
fn answer(step: &Value, tested: &Value, out: &Outcome) -> R<()> {
    if let Some(fill) = tested.get("fill") {
        let Answer::Take(t) = &out.result else {
            return Err("`fill` on a step that is not a take".into());
        };
        let args = &step["args"];
        let mk = args["market"].as_u64().ok_or("market")? as u32;
        let buy = args["side"].as_u64() == Some(BUY as u64);
        same("fill.base", t.base as u128, num(fill, "base")?)?;
        same("fill.quote", t.quote as u128, num(fill, "quote")?)?;
        same("fill.fee", t.fee as u128, num(fill, "fee")?)?;
        let (pool, orders) = parts(mk, buy, t.base, t.quote, out);
        same(
            "fill.pool.base",
            pool.base as u128,
            num(&fill["pool"], "base")?,
        )?;
        same(
            "fill.pool.quote",
            pool.quote as u128,
            num(&fill["pool"], "quote")?,
        )?;
        same(
            "fill.orders.base",
            orders.base as u128,
            num(&fill["orders"], "base")?,
        )?;
        same(
            "fill.orders.quote",
            orders.quote as u128,
            num(&fill["orders"], "quote")?,
        )?;
    }
    if let Some(entered) = tested.get("entered") {
        let Answer::Enter(e) = &out.result else {
            return Err("`entered` on a step that is not an entry".into());
        };
        same("entered.shares", e.shares as u128, num(entered, "shares")?)?;
        same(
            "entered.base",
            e.paid_in.base as u128,
            num(entered, "base")?,
        )?;
        same(
            "entered.quote",
            e.paid_in.quote as u128,
            num(entered, "quote")?,
        )?;
    }
    if let Some(order) = tested.get("order") {
        let Answer::Place(p) = &out.result else {
            return Err("`order` on a step that is not a placing".into());
        };
        let want: u128 = order
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or("order: not a number")?;
        same("order", p.order as u128, want)?;
    }
    Ok(())
}

/// The state after a step against `tested`: balances, shares, pool, orders.
fn state(m: &Model, tested: &Value) -> R<()> {
    let list = |name: &str| -> R<&Vec<Value>> {
        tested
            .get(name)
            .and_then(Value::as_array)
            .ok_or(format!("`{name}` is missing"))
    };
    // The tested vectors play one market, the first.
    let mk = m.markets.get(&1).ok_or("no market 1")?;
    for b in list("balances")? {
        let who = b["account"].as_str().ok_or("account")?;
        let token = b["token"].as_u64().ok_or("token")? as u32;
        same(
            &format!("balance of {who}, token {token}"),
            m.ledger.balance(&Address::spot(who), token) as u128,
            num(b, "amount")?,
        )?;
    }
    for s in list("shares")? {
        let who = s["account"].as_str().ok_or("account")?;
        same(
            &format!("shares of {who}"),
            m.ledger.balance(&Address::spot(who), mk.share_token) as u128,
            num(s, "amount")?,
        )?;
    }
    let pool = tested.get("pool").ok_or("`pool` is missing")?;
    same("pool.base", mk.x as u128, num(pool, "base")?)?;
    same("pool.quote", mk.y as u128, num(pool, "quote")?)?;
    same("pool.feeBase", mk.fx as u128, num(pool, "feeBase")?)?;
    same("pool.feeQuote", mk.fy as u128, num(pool, "feeQuote")?)?;
    same("pool.shares", mk.t as u128, num(pool, "shares")?)?;
    same("pool.product", mk.k, num(pool, "product")?)?;
    let orders = list("orders")?;
    if orders.len() != m.orders.len() {
        return Err(format!(
            "orders resting: ours {:?}, tested {}",
            m.orders.keys().collect::<Vec<_>>(),
            orders.len()
        ));
    }
    for o in orders {
        let id = num(o, "order")? as u64;
        let ours = m
            .orders
            .get(&id)
            .ok_or(format!("order {id} rests there and not here"))?;
        if Some(ours.owner.as_str()) != o["account"].as_str()
            || Some(ours.side as u64) != o["side"].as_u64()
            || Some(ours.kind as u64) != o["kind"].as_u64()
        {
            return Err(format!("order {id}: another owner, side or kind"));
        }
        let limit = crate::math::Ratio {
            quote: num(&o["limit"], "quote")? as u64,
            base: num(&o["limit"], "base")? as u64,
        };
        if crate::math::back(ours.side, limit, Faults::NONE) != Some(ours.price) {
            return Err(format!("order {id}: rests at another price"));
        }
        let (remaining, _) = m.order_figures(id).ok_or("order figures")?;
        same(
            &format!("order {id} still offers"),
            remaining as u128,
            num(o, "offers")?,
        )?;
    }
    Ok(())
}

/// One tested vector through the model: the first figure that differs, or
/// nothing.
pub fn run(v: &Value, faults: Faults) -> R<()> {
    readable(v)?;
    let mut m = vector::setup(v)?;
    m.faults = faults;
    let steps = v
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("`steps` is missing")?;
    for (i, step) in steps.iter().enumerate() {
        let at = |t: String| format!("step {i}: {t}");
        let time = step["time"].as_u64().ok_or(at("time".into()))? as u32;
        let sender = step["sender"].as_str().ok_or(at("sender".into()))?;
        let name = step["action"].as_str().ok_or(at("action".into()))?;
        let act = vector::action(name, &step["args"]).map_err(at)?;
        m.at_block(i as u32 + 1);
        let out = m
            .apply(time, sender, &act)
            .map_err(|t| at(format!("refused `{t}`: the tested model took it")))?;
        let tested = step.get("tested").ok_or(at("`tested` is missing".into()))?;
        answer(step, tested, &out).map_err(at)?;
        if name == "take" {
            // The tested model pays makers at once: claim every open order.
            let open: Vec<(u64, String)> = m
                .orders
                .iter()
                .map(|(id, o)| (*id, o.owner.clone()))
                .collect();
            for (id, owner) in open {
                match m.apply(time, &owner, &Action::Claim { order: id }) {
                    Ok(_) => {}
                    // A claim with nothing to pay is refused and changes nothing.
                    Err(why) if why == "nothing done" => {}
                    Err(why) => {
                        return Err(at(format!("the claim of order {id} is refused `{why}`")))
                    }
                }
            }
        }
        state(&m, tested).map_err(at)?;
    }
    Ok(())
}
