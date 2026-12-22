//! THE TESTED MODEL'S OWN ANSWERS (`vectors/tested/*.tvec.json`, form
//! "tested 1") run through the SERVICE on a test chain with the real token
//! service, every figure compared to the atom. (The same files through the
//! model: `model/src/tested.rs`.)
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
//! compared; orders are numbered from 1 as they are placed.
//!
//! WHAT IS COMPARED: this driver reads from the chain every figure the
//! form has ([`read`]: the step's answer from the action's own result,
//! event and transfers; the rest from the token service's rows and `ex`'s
//! tables), names what the file states ([`stated`]) and compares the two
//! lists both ways ([`differs`]): a figure that differs, a figure the file
//! states and the driver does not read, and a figure the driver reads and
//! the file leaves out are each a failure.
//!
//! THE EXTENDED FORM (a file with `extended`: the protections are read).
//! It states more: `fill.surcharge`, `fill.unfilled`, the two surcharge
//! pots, the clock after every step with the two limits, and steps the
//! tested model REFUSED. Its `config.open` is set with `setOpen` before
//! the first step; steps of one `time` are played in ONE block (a market's
//! clock steps once in a block time), at a whole day of the chain plus the
//! file's time, so that a whole sample of the file is one of the chain.
//!
//! WHAT IS NOT RUN: a file that is not of the form, one that names an
//! `extended` key this driver does not read, one that sets a configuration
//! figure it does not know. It is REFUSED whole, never run in part
//! ([`readable`]).

use super::bench::*;
use super::driver::{self, num, Run, SHIFT};
use crate::math::{self, Price, Ratio};
use crate::rules::{order_figures, paid_row, pool_row};
use crate::two;
use psibase::*;
use serde_json::Value;

type R<T> = Result<T, String>;

/// One figure: its name as a report says it, and its value.
pub type Figure = (String, String);

/// The configuration figures this driver sets: a file that sets another
/// is of a later stage.
const CONFIG: [&str; 2] = ["max_levels", "open"];

/// The keys of the extended form this driver reads.
const EXTENDED: [&str; 6] = [
    "fill.surcharge",
    "fill.unfilled",
    "refused",
    "pool.surchargeBase",
    "pool.surchargeQuote",
    "clock",
];

/// THE TESTED MODEL'S REFUSALS, each with the service's own text for it.
/// (The form compares THAT a step is refused; a refusal nobody listed
/// here is one this driver cannot judge.)
const REFUSALS: [(&str, &str); 1] = [(
    "trade: nothing fills: the relay is at its speed limit and no order rests beyond it",
    "nothing done",
)];

const DAY: u32 = 86_400;

/// Whether the file is of the extended form.
fn extended(v: &Value) -> bool {
    v.get("extended").is_some()
}

/// The form this driver reads, and nothing beyond it.
pub fn readable(v: &Value) -> R<()> {
    if v.get("form").and_then(Value::as_str) != Some("tested 1") {
        return Err("not of the form \"tested 1\"".into());
    }
    if let Some(keys) = v.get("extended") {
        for key in list(keys)? {
            let key = text(key)?;
            if !EXTENDED.contains(&key) {
                return Err(format!(
                    "the vector carries the `extended` key `{key}`, which this driver does not read: not run"
                ));
            }
        }
    }
    if let Some(config) = v.get("config") {
        let config = config.as_object().ok_or("`config` is not an object")?;
        if let Some(key) = config.keys().find(|k| !CONFIG.contains(&k.as_str())) {
            return Err(format!(
                "the vector sets `config.{key}`, which this driver does not know: not run"
            ));
        }
        // The protections are opened only for a file that states them.
        if config.contains_key("open") && !extended(v) {
            return Err("the vector sets `config.open` and is not `extended`: not run".into());
        }
    }
    Ok(())
}

/// A whole number of a file: a decimal string or a JSON number.
fn digits(v: &Value) -> R<String> {
    match v {
        Value::Number(n) if n.is_u64() => Ok(n.to_string()),
        // (A clock's average is a logarithm: it has a sign.)
        Value::String(s) if s.parse::<u128>().is_ok() || s.parse::<i128>().is_ok() => Ok(s.clone()),
        other => Err(format!("not a whole number: {other}")),
    }
}

fn text(v: &Value) -> R<&str> {
    v.as_str().ok_or(format!("not a text: {v}"))
}

fn list(v: &Value) -> R<&Vec<Value>> {
    v.as_array().ok_or(format!("not a list: {v}"))
}

/// An object with exactly these members.
fn members<'a>(v: &'a Value, names: &[&str]) -> R<&'a serde_json::Map<String, Value>> {
    let o = v.as_object().ok_or(format!("not an object: {v}"))?;
    if o.len() != names.len() || names.iter().any(|n| !o.contains_key(*n)) {
        return Err(format!("{v} does not have exactly the members {names:?}"));
    }
    Ok(o)
}

/// Every number under `v`, named by its path.
fn leaves(name: &str, v: &Value, out: &mut Vec<Figure>) -> R<()> {
    match v {
        Value::Object(o) => {
            for (key, v) in o {
                leaves(&format!("{name}.{key}"), v, out)?;
            }
            Ok(())
        }
        other => {
            out.push((name.to_string(), digits(other)?));
            Ok(())
        }
    }
}

/// An account as both lists name it.
fn account(name: &str) -> String {
    acct(name).to_string()
}

fn price_text(p: Price) -> String {
    format!("{} * 2^{}", p.m, p.x)
}

/// EVERY figure `tested` states for a step, named. A member the form does
/// not have is an error, never skipped.
pub fn stated(tested: &Value) -> R<Vec<Figure>> {
    let mut out = Vec::new();
    let o = tested.as_object().ok_or("`tested` is not an object")?;
    for (key, v) in o {
        match key.as_str() {
            "fill" | "entered" | "pool" | "clock" => leaves(key, v, &mut out)?,
            "order" => out.push(("order".into(), digits(v)?)),
            "refused" => {
                let said = text(v)?;
                let ours = REFUSALS.iter().find(|r| r.0 == said).ok_or(format!(
                    "the tested model refuses `{said}`: no refusal this driver knows"
                ))?;
                out.push(("refused".into(), ours.1.into()));
            }
            "balances" => {
                for b in list(v)? {
                    let b = members(b, &["account", "token", "amount"])?;
                    out.push((
                        format!(
                            "balance of {}, token {}",
                            account(text(&b["account"])?),
                            digits(&b["token"])?
                        ),
                        digits(&b["amount"])?,
                    ));
                }
            }
            "shares" => {
                for s in list(v)? {
                    let s = members(s, &["account", "amount"])?;
                    out.push((
                        format!("shares of {}", account(text(&s["account"])?)),
                        digits(&s["amount"])?,
                    ));
                }
            }
            "orders" => {
                let mut ids = Vec::new();
                for o in list(v)? {
                    let o = members(o, &["order", "account", "side", "kind", "limit", "offers"])?;
                    let id = digits(&o["order"])?;
                    let side = digits(&o["side"])?;
                    let limit = members(&o["limit"], &["quote", "base"])?;
                    let limit = Ratio {
                        quote: digits(&limit["quote"])?
                            .parse()
                            .map_err(|_| "limit.quote")?,
                        base: digits(&limit["base"])?.parse().map_err(|_| "limit.base")?,
                    };
                    // An order rests at its limit rounded back onto the grid (N3).
                    let price = Some(limit)
                        .filter(|l| l.valid())
                        .and_then(|l| math::back(side == math::BID.to_string(), l))
                        .ok_or(format!("order {id}: its limit is no price"))?;
                    out.push((
                        format!("order {id}: account"),
                        account(text(&o["account"])?),
                    ));
                    out.push((format!("order {id}: side"), side));
                    out.push((format!("order {id}: kind"), digits(&o["kind"])?));
                    out.push((format!("order {id}: price"), price_text(price)));
                    out.push((format!("order {id}: offers"), digits(&o["offers"])?));
                    ids.push(id);
                }
                out.push(("orders resting".into(), ids.join(" ")));
            }
            other => {
                return Err(format!(
                    "`tested` states `{other}`, which this driver does not read"
                ))
            }
        }
    }
    Ok(out)
}

/// The first difference between what the service did (`ours`) and what
/// the file states (`tested`): a figure that differs, one the file states
/// and nobody read, one that was read and the file leaves out.
pub fn differs(ours: &[Figure], tested: &[Figure]) -> R<()> {
    for (n, (name, _)) in tested.iter().enumerate() {
        if tested[..n].iter().any(|t| t.0 == *name) {
            return Err(format!("{name}: stated twice by the tested file"));
        }
    }
    for (name, o) in ours {
        match tested.iter().find(|t| t.0 == *name) {
            Some((_, t)) if t == o => {}
            Some((_, t)) => return Err(format!("{name}: ours {o}, tested {t}")),
            None => return Err(format!("{name}: ours {o}, not stated by the tested file")),
        }
    }
    match tested.iter().find(|t| ours.iter().all(|o| o.0 != t.0)) {
        Some((name, t)) => Err(format!("{name}: tested {t}, not read from the chain")),
        None => Ok(()),
    }
}

fn sub(what: &str, a: u64, b: u64) -> R<u64> {
    a.checked_sub(b)
        .ok_or(format!("{what}: {a} is less than {b}"))
}

/// The step's own answer, from what the action returned, said and sent.
/// `more`: the extended form's figures too. `held`: the step's block is
/// not over, so its events are not out yet.
fn answer(action: &str, args: &Value, done: &Done, more: bool, held: bool) -> R<Vec<Figure>> {
    let mut out = Vec::new();
    if let Some(why) = &done.refused {
        return Ok(vec![("refused".into(), why.clone())]);
    }
    let mut put = |name: &str, v: u64| out.push((name.to_string(), v.to_string()));
    let result = |name: &str| -> R<u64> {
        done.result[name]
            .as_u64()
            .ok_or(format!("the result has no `{name}`: {}", done.result))
    };
    match action {
        "take" => {
            let market = driver::arg(args, "market") as u32;
            let buy = driver::arg(args, "side") == math::BUY as u64;
            let (base, quote) = (result("base")?, result("quote")?);
            // What reached the makers is what went into PAID (in the token
            // the taker hands over).
            let to_paid: u64 = done
                .sent
                .iter()
                .filter(|s| s.to == paid_row(EX, market))
                .map(|s| s.amount)
                .sum();
            // What the pool's row sent the taker.
            let from_pool: u64 = done
                .sent
                .iter()
                .filter(|s| s.from == pool_row(EX, market) && s.to != paid_row(EX, market))
                .map(|s| s.amount)
                .sum();
            // What the pool traded: the trade's own event says it. In a
            // block that is held the event is not out yet: a buyer's base
            // from the pool is what the pool's row sent him, a seller's
            // base to the pool is all that did not go to the makers.
            let pool_base = if !held {
                done.events
                    .iter()
                    .find(|e| e["name"] == "traded")
                    .map_or(0, |e| num(&e["fields"][5]))
            } else if buy {
                from_pool
            } else {
                sub("fill.pool.base", base, to_paid)?
            };
            let (pool_quote, orders_base, orders_quote) = if buy {
                (
                    sub("fill.pool.quote", quote, to_paid)?,
                    sub("fill.orders.base", base, pool_base)?,
                    to_paid,
                )
            } else {
                // The pool's own delivery of quote to the seller: the rest
                // came from the levels' rows.
                (
                    from_pool,
                    to_paid,
                    sub("fill.orders.quote", quote, from_pool)?,
                )
            };
            put("fill.base", base);
            put("fill.quote", quote);
            put("fill.fee", result("fee")?);
            put("fill.pool.base", pool_base);
            put("fill.pool.quote", pool_quote);
            put("fill.orders.base", orders_base);
            put("fill.orders.quote", orders_quote);
            if more {
                put("fill.surcharge", result("surcharge")?);
                // What the take named and did not fill.
                put(
                    "fill.unfilled",
                    sub("fill.unfilled", driver::arg(args, "amount"), base)?,
                );
            }
        }
        "enterPool" | "enterInProportion" => {
            let paid_in = |name: &str| -> R<u64> {
                done.result["paidIn"][name]
                    .as_u64()
                    .ok_or(format!("the result has no `paidIn.{name}`"))
            };
            put("entered.shares", result("shares")?);
            put("entered.base", paid_in("base")?);
            put("entered.quote", paid_in("quote")?);
        }
        "placeLimit" => put("order", result("order")?),
        _ => {}
    }
    Ok(out)
}

/// Where the service stands: every account's balances and shares, the
/// pool, the orders resting. From the token service's rows and `ex`'s own.
fn state(run: &Run, vector: &Value) -> R<Vec<Figure>> {
    let mut out = Vec::new();
    let accounts: Vec<&str> = list(&vector["accounts"])?
        .iter()
        .map(text)
        .collect::<R<_>>()?;
    let tokens: Vec<u64> = list(&vector["tokens"])?
        .iter()
        .map(|t| driver::arg(t, "id"))
        .collect();
    // The tested vectors play one market, the first.
    let market = run
        .b
        .markets()
        .into_iter()
        .find(|m| m.id == 1)
        .ok_or("no market 1")?;
    for who in &accounts {
        for token in &tokens {
            out.push((
                format!("balance of {}, token {token}", account(who)),
                run.b.spot(acct(who), run.token(*token)).to_string(),
            ));
        }
    }
    for who in &accounts {
        out.push((
            format!("shares of {}", account(who)),
            run.b.spot(acct(who), market.share_token).to_string(),
        ));
    }
    let pool = run.b.pool(market.id);
    out.push(("pool.base".into(), pool.x.to_string()));
    out.push(("pool.quote".into(), pool.y.to_string()));
    out.push(("pool.feeBase".into(), pool.fx.to_string()));
    out.push(("pool.feeQuote".into(), pool.fy.to_string()));
    out.push(("pool.shares".into(), pool.t.to_string()));
    out.push(("pool.product".into(), pool.k.to_string()));
    let pots = run.b.pots(market.id);
    if extended(vector) {
        out.push(("pool.surchargeBase".into(), pots.0.to_string()));
        out.push(("pool.surchargeQuote".into(), pots.1.to_string()));
        // The clock as the step left it; the deviation and the two limits
        // by the service's own functions from its rows.
        let c = run.b.clock(market.id).ok_or("no clock row")?;
        let params = run.b.params(market.id).ok_or("no figures")?;
        let stops = two::stops(pool.k, c.slow, params.speedPpm).unwrap_or([0, 0]);
        out.push(("clock.slow".into(), c.slow.to_string()));
        out.push(("clock.variance".into(), c.variance.to_string()));
        out.push(("clock.sample".into(), c.sample.to_string()));
        out.push(("clock.sum".into(), c.sum.to_string()));
        out.push((
            "clock.deviation".into(),
            two::one_deviation(&c, &params).to_string(),
        ));
        out.push(("clock.sellLimit".into(), stops[0].to_string()));
        out.push(("clock.buyLimit".into(), stops[1].to_string()));
    } else if pots != (0, 0) {
        // A file without the protections states no pot: there is none.
        return Err(format!(
            "surcharge pots {pots:?} with the protections closed"
        ));
    }
    let gens = run.b.gens();
    let mut ids = Vec::new();
    for o in run.b.orders() {
        let id = o.id;
        let g = gens
            .iter()
            .find(|g| (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g))
            .ok_or(format!("order {id} is of no generation"))?;
        let (offers, _) = order_figures(&o, g).map_err(|e| format!("order {id}: {e}"))?;
        out.push((format!("order {id}: account"), o.owner.to_string()));
        out.push((format!("order {id}: side"), o.side.to_string()));
        out.push((format!("order {id}: kind"), o.kind.to_string()));
        out.push((
            format!("order {id}: price"),
            price_text(Price::from_rank(o.rank)),
        ));
        out.push((format!("order {id}: offers"), offers.to_string()));
        ids.push(id.to_string());
    }
    out.push(("orders resting".into(), ids.join(" ")));
    Ok(out)
}

/// Plays a tested vector through the service and hands `each` step what
/// the service did in it and where it stood after it, under the names of
/// [`stated`], before the next step is played. What must hold in any case
/// is held here: a claim is refused only for having nothing to pay, and
/// the audit (I1 to I6, S1) finds nothing. (A step the service refuses is
/// the figure `refused`, with its text: the file states it or it does not.)
fn play_steps(
    chain: Chain,
    vector: &Value,
    each: &mut dyn FnMut(&Value, Vec<Figure>) -> R<()>,
) -> R<()> {
    readable(vector)?;
    let mut run = driver::setup(chain, vector)?;
    let more = extended(vector);
    if let Some(open) = vector["config"].get("open") {
        let open = num(open) as u32;
        if let Some(why) = run.b.set_open(EX, open).refused {
            return Err(format!("setOpen({open}) is refused `{why}`"));
        }
    }
    run.b.chain.start_block();
    super::events::taken(&run.b.chain);
    // The extended form: the file's second 0 is a whole day of the chain,
    // and steps of one second are of one block.
    let day = (run.b.now() / DAY + 1) * DAY;
    run.b.held = more;
    let mut block = None;
    for (i, step) in list(&vector["steps"])?.iter().enumerate() {
        let action = text(&step["action"])?;
        let sender = acct(text(&step["sender"])?);
        let at = |what: String| format!("step {i}: {what}");
        let time = num(&step["time"]) as u32;
        if !more {
            run.b
                .chain
                .start_block_at(BlockTime::from_ticks((SHIFT + time).max(run.b.now() + 1)));
        } else if block != Some(time) {
            if block.is_some_and(|b| b > time) {
                return Err(at(format!("time {time} is before the step before it")));
            }
            run.b
                .chain
                .start_block_at(BlockTime::from_ticks(day + time));
            block = Some(time);
        }
        let done = run.play(sender, action, &step["args"]);
        let mut faults = Bench::s1(sender, &done);
        let mut ours = answer(action, &step["args"], &done, more, more).map_err(at)?;
        if action == "take" && done.refused.is_none() {
            // The tested model pays makers at once: claim every open order.
            for o in run.b.orders() {
                let claimed = run.b.claim(o.owner, o.id);
                match claimed.refused.as_deref() {
                    // A claim with nothing to pay is refused and changes nothing.
                    None | Some("nothing done") => {}
                    Some(why) => {
                        return Err(at(format!(
                            "the claim of order {} is refused `{why}`",
                            o.id
                        )))
                    }
                }
                faults.extend(Bench::s1(o.owner, &claimed));
            }
        }
        ours.extend(state(&run, vector).map_err(at)?);
        faults.extend(run.b.audit());
        if !faults.is_empty() {
            return Err(at(format!("the audit: {faults:#?}")));
        }
        each(step, ours).map_err(at)?;
    }
    if more {
        // WHAT A PAGE IS TOLD at the end: the query service's clock, limits
        // and pots of the market are the file's last.
        run.b.chain.start_block();
        let last = list(&vector["steps"])?
            .last()
            .and_then(|s| s.get("tested"))
            .ok_or("no last step")?;
        asked(&run, last).map_err(|why| format!("the queries at the end: {why}"))?;
    }
    Ok(())
}

/// The query service's answer for market 1's clock and surcharge pots
/// against what `tested` states: each figure of `clock` but its time, and
/// the two pots.
fn asked(run: &Run, tested: &Value) -> R<()> {
    let query = "{ public { market(id: 1) { clock { slow variance sample sum deviation sellLimit buyLimit } surchargePot { base quote } } } }";
    let got = super::queries::ask(&run.b.chain, None, query)?;
    let market = &got["public"]["market"];
    let mut ours = Vec::new();
    leaves("clock", &market["clock"], &mut ours)?;
    ours.push((
        "pool.surchargeBase".into(),
        digits(&market["surchargePot"]["base"])?,
    ));
    ours.push((
        "pool.surchargeQuote".into(),
        digits(&market["surchargePot"]["quote"])?,
    ));
    let mut want = Vec::new();
    leaves("clock", &tested["clock"], &mut want)?;
    for name in ["surchargeBase", "surchargeQuote"] {
        want.push((format!("pool.{name}"), digits(&tested["pool"][name])?));
    }
    differs(&ours, &want)
}

/// What the service did in each step of a tested vector, with nothing
/// compared to what the file states.
pub fn read(chain: Chain, vector: &Value) -> R<Vec<Vec<Figure>>> {
    let mut out = Vec::new();
    play_steps(chain, vector, &mut |_, ours| {
        out.push(ours);
        Ok(())
    })?;
    Ok(out)
}

/// One tested vector through the service: the first figure that differs,
/// in the order of the steps, or nothing.
pub fn run(chain: Chain, vector: &Value) -> R<()> {
    play_steps(chain, vector, &mut |step, ours| {
        let tested = step.get("tested").ok_or("`tested` is missing")?;
        differs(&ours, &stated(tested)?)
    })
}

/// The files, by name: a file that is missing fails, and a file nobody
/// listed is not run. Nine of stage 1, then the eight with the protections.
const FILES: [&str; 19] = [
    "tested-first-buy",
    "tested-first-sell",
    "tested-pool-legs",
    "tested-orders-as-found",
    "tested-orders-in-part",
    "tested-hand-over",
    "tested-entry-first",
    "tested-ask-filled-whole",
    "tested-bid-filled-whole",
    "tested-limit-buy",
    "tested-limit-sell",
    "tested-limit-order-beyond",
    "tested-order-past-the-stop",
    "tested-two-orders-on-the-way",
    "tested-surcharge-buy",
    "tested-surcharge-sell",
    "tested-surcharge-ask-whole",
    "tested-surcharge-bid-whole",
    "tested-surcharge-ask-reached-early",
];

fn file(name: &str) -> Value {
    let path = format!("{}/{name}.tvec.json", driver::folder("vectors/tested"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// One file of the folder (the build lists them: `service/build.rs`). One
/// of the nine is played and must agree in every figure; any other must
/// be a file this driver refuses, and is not played.
fn play(name: &str) {
    let vector = file(name);
    if !FILES.contains(&name) {
        let why = readable(&vector).expect_err(&format!("{name} is not listed and would run"));
        println!("tested vector {name}: NOT RUN: {why}");
        return;
    }
    if let Err(why) = run(driver::fresh_chain(), &vector) {
        panic!("tested vector {name}: {why}");
    }
}

/// The seventeen are there and of the form (a file that is missing has
/// no generated test to fail).
#[test]
fn the_listed_files_are_there_and_readable() {
    for name in FILES {
        assert_eq!(readable(&file(name)), Ok(()), "{name}");
    }
}

/// A file of another form, with an `extended` key this driver does not
/// read, with a configuration figure it does not know, or that opens the
/// protections without stating them, is refused whole: no step of it is
/// run.
#[test]
fn a_file_this_driver_cannot_read_is_refused_not_run() {
    let mut v = file("tested-limit-buy");
    v["extended"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("fill.borrowed"));
    assert!(readable(&v).unwrap_err().contains("fill.borrowed"));
    let mut v = file("tested-first-buy");
    v["form"] = serde_json::json!("tested 2");
    assert!(readable(&v).unwrap_err().contains("form"));
    let mut v = file("tested-first-buy");
    v["config"]["margin"] = serde_json::json!(1);
    assert!(readable(&v).unwrap_err().contains("config.margin"));
    let mut v = file("tested-first-buy");
    v["config"]["open"] = serde_json::json!(2);
    assert!(readable(&v).unwrap_err().contains("config.open"));
    // Refused before anything is played: its first step is one nobody
    // could play (the driver stops at an action it does not know).
    v["steps"][0]["action"] = serde_json::json!("noSuchAction");
    assert!(run(driver::fresh_chain(), &v)
        .unwrap_err()
        .contains("config.open"));
}

/// A refusal of the tested model that nobody listed is not judged: the
/// file is not called passed.
#[test]
fn a_refusal_this_driver_does_not_know_is_an_error() {
    let v = serde_json::json!({ "refused": "trade: something new" });
    assert!(stated(&v).unwrap_err().contains("something new"));
}

/// Every leaf under `v`, by its path.
fn paths(v: &Value, here: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Object(o) => {
            for (key, v) in o {
                here.push(key.clone());
                paths(v, here, out);
                here.pop();
            }
        }
        Value::Array(a) => {
            for (n, v) in a.iter().enumerate() {
                here.push(n.to_string());
                paths(v, here, out);
                here.pop();
            }
        }
        _ => out.push(here.clone()),
    }
}

fn at_path<'a>(v: &'a mut Value, path: &[String]) -> &'a mut Value {
    path.iter().fold(v, |v, key| match v {
        Value::Array(a) => &mut a[key.parse::<usize>().unwrap()],
        other => &mut other[key.as_str()],
    })
}

/// One leaf made another value of its kind: a figure one more, a limit's
/// member doubled (so that it is another price of the grid), a side, a
/// kind or a token the other one, an account another account.
fn bend(leaf: &mut Value, path: &[String]) {
    let name = path.last().unwrap().as_str();
    let within_limit = path.len() >= 2 && path[path.len() - 2] == "limit";
    *leaf = match &*leaf {
        Value::Number(n) => {
            let n = n.as_u64().unwrap();
            match name {
                "side" | "kind" => serde_json::json!(1 - n),
                "token" => serde_json::json!(3 - n),
                other => panic!("a number named {other}"),
            }
        }
        Value::String(s) => match s.parse::<u128>() {
            Ok(n) if within_limit => serde_json::json!((n * 2).to_string()),
            Ok(n) => serde_json::json!((n + 1).to_string()),
            Err(_) if s == "other" => serde_json::json!("lp"),
            Err(_) => serde_json::json!("other"),
        },
        other => panic!("a leaf {other}"),
    };
}

/// THE DRIVER COMPARES EVERY FIGURE A FILE STATES: each leaf of each
/// step's `tested`, made another value, is seen; and so is each member
/// left out. (Four files that between them have every member of the form:
/// orders with a fill, entries, and of the extended form a refused step,
/// a take the limit cut and an order filled beyond it.)
#[test]
fn every_figure_a_file_states_is_compared() {
    let mut kinds = std::collections::BTreeSet::new();
    for name in [
        "tested-orders-in-part",
        "tested-entry-first",
        "tested-limit-buy",
        "tested-limit-order-beyond",
    ] {
        let vector = file(name);
        let ours = read(driver::fresh_chain(), &vector).unwrap_or_else(|e| panic!("{name}: {e}"));
        for (i, step) in vector["steps"].as_array().unwrap().iter().enumerate() {
            let tested = &step["tested"];
            let seen = |bent: &Value| stated(bent).and_then(|t| differs(&ours[i], &t));
            // (Compared as it is, with nothing changed, in the file's own test.)
            let mut all = Vec::new();
            paths(tested, &mut Vec::new(), &mut all);
            for path in all {
                let mut bent = tested.clone();
                bend(at_path(&mut bent, &path), &path);
                assert!(
                    seen(&bent).is_err(),
                    "{name}, step {i}: {path:?} changed is not seen"
                );
                kinds.insert(format!(
                    "{}.{}",
                    path[0],
                    path.last()
                        .filter(|_| path.len() > 1)
                        .map_or("", |l| l.as_str())
                ));
            }
            for key in tested.as_object().unwrap().keys() {
                let mut bent = tested.clone();
                bent.as_object_mut().unwrap().remove(key);
                assert!(
                    seen(&bent).is_err(),
                    "{name}, step {i}: `{key}` left out is not seen"
                );
            }
            // One entry of a list left out, and a member the form does not have.
            for key in ["balances", "shares", "orders"] {
                let mut bent = tested.clone();
                if bent[key].as_array_mut().unwrap().pop().is_some() {
                    assert!(
                        seen(&bent).is_err(),
                        "{name}, step {i}: an entry of `{key}` left out is not seen"
                    );
                }
            }
            let mut bent = tested.clone();
            bent["surcharge"] = serde_json::json!("1");
            assert!(seen(&bent).unwrap_err().contains("surcharge"));
            // A figure the form has a place for and nobody reads from the
            // chain: one more member of the pool, one more balance.
            let unread = "not read from the chain";
            let mut bent = tested.clone();
            bent["pool"]["surcharge"] = serde_json::json!("1");
            assert!(seen(&bent).unwrap_err().contains(unread), "{name}, {i}");
            let mut bent = tested.clone();
            bent["balances"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({ "account": "nobody", "token": 1, "amount": "0" }));
            assert!(seen(&bent).unwrap_err().contains(unread), "{name}, {i}");
        }
    }
    // Every member of the form was among them.
    let want = [
        "balances.account",
        "balances.amount",
        "balances.token",
        "clock.buyLimit",
        "clock.deviation",
        "clock.sample",
        "clock.sellLimit",
        "clock.slow",
        "clock.sum",
        "clock.variance",
        "entered.base",
        "entered.quote",
        "entered.shares",
        "fill.base",
        "fill.fee",
        "fill.quote",
        "fill.surcharge",
        "fill.unfilled",
        "order.",
        "orders.account",
        "orders.base",
        "orders.kind",
        "orders.offers",
        "orders.order",
        "orders.quote",
        "orders.side",
        "pool.base",
        "pool.feeBase",
        "pool.feeQuote",
        "pool.product",
        "pool.quote",
        "pool.shares",
        "pool.surchargeBase",
        "pool.surchargeQuote",
        "refused.",
        "shares.account",
        "shares.amount",
    ];
    assert_eq!(kinds.into_iter().collect::<Vec<_>>(), want);
}

// One test per file of `vectors/tested`: `tested_<name>`.
include!(concat!(env!("OUT_DIR"), "/tested_tests.rs"));
