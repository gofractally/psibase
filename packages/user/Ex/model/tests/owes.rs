//! `ex-vec owes`: what the tool says an account owes, for one vector, held
//! to the model's own functions. A walk of the page compares the page's
//! figures with this command's; here the command is held, so that the walk
//! is not held to a tool nobody checks.
//!
//! Two sides. (1) THE VECTOR'S OWN EVENTS (what the service is held to):
//! the margin rows, the token owed, the principal and the cost are the
//! position event's; the amount owed, the rate a year and a day's interest
//! are `margin::owed`, `margin::per_year` and `margin::interest` asked of
//! the debt event's figures. (2) THE MODEL PLAYED BESIDE IT: the level is
//! the largest figure with which `margin::opening_ok` holds, against the
//! pool after the step and before it, the forced-cover price is
//! `cover::forced_cover` of `Model::line_of`, and what the loan has won or
//! lost is `Model::profit` (the rule itself is held by tests/profit.rs).
//!
//! The vector is played twice: as it is, and cut after its purchase with
//! one order more that the opening rule refuses (a step the model refuses
//! changes nothing, and the tool says the model's own words for it).

mod common;
use ex_model::cover::forced_cover;
use ex_model::fault::Faults;
use ex_model::{margin, math, vector, Address, Model};
use serde_json::{json, Value};
use std::process::Command;

const NAME: &str = "margin-buy-borrows";
const WHO: &str = "carol";
const MARKET: u32 = 1;

fn n(v: &Value) -> u128 {
    match v {
        Value::String(s) => s.parse().unwrap(),
        other => other.as_u64().unwrap() as u128,
    }
}

/// The newest event of that name whose first fields are `key`, among `events`.
fn newest<'a>(events: &'a [Value], name: &str, key: &[Value]) -> Option<&'a Vec<Value>> {
    events.iter().rev().find_map(|e| {
        let fields = e["fields"].as_array()?;
        (e["name"] == name && fields.len() >= key.len() && fields[..key.len()] == *key)
            .then_some(fields)
    })
}

/// The model's figures of the level and the forced-cover price, of the
/// model as it stands after a step (`before`: the pool before the step).
fn played(m: &Model, before: (u64, u64, u128), time: u32) -> Option<Value> {
    let mk = m.markets.get(&MARKET)?;
    let p = m.s2.margin.positions.get(&(WHO.to_string(), MARKET))?;
    let d = m.s2.margin.debts.get(&(MARKET, p.token))?;
    let pp = m.s2.markets.get(&MARKET)?.params.pos;
    let ratio = m.s2.margin.ratio(MARKET, p.token, p.step, Faults::NONE);
    let ok = |(x, y, k): (u64, u64, u128), figure: u32| {
        let pool = if p.token == mk.base {
            margin::Pool { xd: x, xc: y, k }
        } else {
            margin::Pool { xd: y, xc: x, k }
        };
        let with = margin::PositionParams {
            open_margin_ppm: figure,
            ..pp
        };
        margin::opening_ok(d.shares, d.sd, ratio, pool, mk.fee_ppm, &with, Faults::NONE)
    };
    let level = |pool| math::largest(u32::MAX as u64, |figure| ok(pool, figure as u32));
    let line = forced_cover(&m.line_of(WHO, MARKET)?.1, time, Faults::NONE);
    let pair =
        |p: ex_model::Pair| json!({ "base": p.base.to_string(), "quote": p.quote.to_string() });
    Some(json!({
        "level": level((mk.x, mk.y, mk.k)),
        "levelBefore": level(before),
        "at": line.map(|l| pair(l.at)),
        "inADay": line.map(|l| pair(l.in_a_day)),
        "dueAt": line.and_then(|l| l.due_at),
        "openAt": pp.open_margin_ppm,
    }))
}

/// What the tool says of the vector in `file`.
fn tool(file: &std::path::Path) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_ex-vec"))
        .arg("owes")
        .arg(file)
        .output()
        .expect("the tool runs");
    assert!(
        out.status.success(),
        "ex-vec owes: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).expect("the tool writes JSON")
}

/// `said` (the tool's answer for `v`) is, step by step, what the model's own
/// functions say. Answers the steps after which she owes, and the steps the
/// model refused.
fn held(v: &Value, said: &Value) -> (usize, usize) {
    let steps = v["steps"].as_array().unwrap();
    let told = said["steps"].as_array().expect("a figure for each step");
    assert_eq!(told.len(), steps.len(), "one answer a step");
    let mut m = vector::setup(v).unwrap();
    let (mut block, mut block_time) = (0u32, None);
    let mut events: Vec<Value> = vec![];
    let (mut owing, mut refusals) = (0, 0);
    for (i, step) in steps.iter().enumerate() {
        let time = step["time"].as_u64().unwrap() as u32;
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        if block_time != Some(time) {
            block += 1;
            block_time = Some(time);
        }
        m.at_block(block);
        let before = m.markets.get(&MARKET).map(|k| (k.x, k.y, k.k));
        assert_eq!(told[i]["time"], json!(time), "step {i}: its time");
        match m.step(time, step["sender"].as_str().unwrap(), &act) {
            Ok((next, _)) => {
                m = next;
                events.extend(step["expect"]["events"].as_array().unwrap().iter().cloned());
                assert_eq!(told[i]["refused"], Value::Null, "step {i}: not refused");
            }
            // A step the model refuses: its words, and nothing changed (the events are as they were).
            Err(text) => {
                refusals += 1;
                assert_eq!(
                    told[i]["refused"],
                    json!(text),
                    "step {i}: the model's own words for its refusal"
                );
            }
        }
        let of = &told[i]["accounts"][WHO][MARKET.to_string()];
        // (1) the vector's own events
        let Some(position) = newest(&events, "positionChanged", &[json!(WHO), json!(MARKET)])
        else {
            assert_eq!(
                told[i]["accounts"].get(WHO),
                None,
                "step {i}: nothing of {WHO} before her first move"
            );
            continue;
        };
        assert_eq!(of["held"], position[2], "step {i}: the margin rows");
        // What the model keeps is what the rows say (the margin row's two balances).
        let row = Address::margin(WHO, MARKET);
        let mk = m.markets.get(&MARKET).unwrap();
        assert_eq!(
            of["held"],
            json!([
                m.ledger.balance(&row, mk.base).to_string(),
                m.ledger.balance(&row, mk.quote).to_string()
            ]),
            "step {i}: the model's rows"
        );
        let token = position[3].as_u64().unwrap() as u32;
        if token == 0 {
            assert_eq!(of["owes"], Value::Null, "step {i}: nothing is owed");
            continue;
        }
        owing += 1;
        let debt = newest(&events, "debtChanged", &[json!(MARKET), json!(token)])
            .expect("the debt row of the token owed");
        let (sd, shares, rate) = (n(&debt[2]), n(&debt[3]), n(&debt[4]));
        let amount = margin::owed(n(&position[4]), sd, shares);
        let other = if token == mk.base { 1 } else { 0 };
        let events_say = json!({
            "token": token,
            "amount": amount.to_string(),
            "collateral": position[2][other],
            "ratePpm": math::largest(u32::MAX as u64, |ppm| margin::per_year(ppm as u32) <= rate),
            "interestDay": ((margin::interest(margin::fp(amount), rate, 86_400, Faults::NONE) >> margin::FP) as u64).to_string(),
            "principal": position[6],
            "cost": position[7],
            "asOf": debt[6],
        });
        for (key, figure) in events_say.as_object().unwrap() {
            assert_eq!(
                &of["owes"][key], figure,
                "step {i}: `{key}`, by the vector's events"
            );
        }
        // (2) the model played beside it
        let model_says = played(&m, before.unwrap(), time).expect("the model has the position");
        for key in ["level", "levelBefore", "at", "inADay", "dueAt"] {
            assert_eq!(
                of["owes"][key], model_says[key],
                "step {i}: `{key}`, by the model"
            );
        }
        // What the loan has won or lost: the model's own read, figure for figure; and a figure after every
        // such step of this play (all of her loan has traded: none of it waits in an order).
        let read = m.profit(WHO, MARKET).map(|won| {
            json!({
                "amount": won.amount.to_string(),
                "loss": won.loss,
                "ppm": won.ppm,
                "interest": won.interest.to_string(),
            })
        });
        assert_eq!(
            (&of["owes"]["profit"], read.is_some()),
            (&json!(read), true),
            "step {i}: `profit`, by the model's read (a figure: all of her loan has traded)"
        );
        // The model took the steps that brought this about, so the opening rule held: the level is at or over the market's own figure.
        assert!(
            of["owes"]["level"].as_u64().unwrap() >= model_says["openAt"].as_u64().unwrap(),
            "step {i}: the level is under the rule's"
        );
    }
    (owing, refusals)
}

#[test]
fn owes_says_what_the_models_own_functions_say() {
    let v = common::file(NAME);
    let said = tool(&common::dir().join(format!("stage2/{NAME}.vec.json")));
    // The vector is the one meant: she owes after three of its steps, and nothing of it is refused.
    assert_eq!(
        held(&v, &said),
        (3, 0),
        "the steps after which {WHO} owes, and those refused"
    );
    let steps = v["steps"].as_array().unwrap();
    let of = |i: usize| &said["steps"][i]["accounts"][WHO][MARKET.to_string()]["owes"];
    // What she owes right after the purchase is what the purchase borrowed (the take's own result), to the atom, at a
    // level over 1.25; the purchase moved the pool, so the level against the pool before it is another.
    let bought = of(2);
    assert_eq!(bought["amount"], steps[2]["expect"]["result"]["borrowed"]);
    assert_eq!(
        bought["principal"],
        steps[2]["expect"]["result"]["borrowed"]
    );
    assert!(
        bought["level"].as_u64().unwrap() >= 1_250_000,
        "the purchase stands at 1.25 or over"
    );
    assert!(
        bought["levelBefore"].as_u64().unwrap() < bought["level"].as_u64().unwrap(),
        "the level before a purchase is another"
    );
    // A day later interest is in what is owed: more than the principal left after the part paid back.
    assert!(
        n(&of(3)["amount"]) > n(&of(3)["principal"]),
        "interest is in the amount owed"
    );
    assert!(n(&of(3)["interestDay"]) > 0, "a day's interest is said");
    // What she owes before her last move is what that move pays back, to the atom (the vector's own transfer).
    let last = steps[5]["expect"]["transfers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["memo"] == "Margin repayment")
        .expect("the last move pays back");
    assert_eq!(of(4)["amount"], last["amount"]);

    // AN ORDER THE RULE REFUSES, a second after the purchase: ten times as much again, on the same collateral.
    let mut cut = v.clone();
    let kept: Vec<Value> = steps[..3].to_vec();
    let mut more = steps[2].clone();
    more["time"] = json!(steps[2]["time"].as_u64().unwrap() + 1);
    more["args"]["amount"] = json!("100000000");
    more["expect"] = json!({ "events": [] });
    cut["steps"] = Value::Array([kept, vec![more]].concat());
    let file = std::env::temp_dir().join(format!("ex-vec-owes-{}.vec.json", std::process::id()));
    std::fs::write(&file, serde_json::to_string(&cut).unwrap()).unwrap();
    let said = tool(&file);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(
        held(&cut, &said),
        (2, 1),
        "the steps after which {WHO} owes, and those refused"
    );
    let refused = said["steps"][3]["refused"]
        .as_str()
        .expect("the order is refused");
    assert!(!refused.is_empty(), "a refusal has its words");
    // Refused: she owes what she owed, and holds what she held.
    let at = |i: usize| &said["steps"][i]["accounts"][WHO][MARKET.to_string()];
    assert_eq!(at(3)["held"], at(2)["held"]);
    assert_eq!(at(3)["owes"]["amount"], at(2)["owes"]["amount"]);
}
