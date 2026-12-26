//! THE STAGE 2 VECTORS (`vectors/stage2/*.vec.json`, written by the model)
//! through the SERVICE on a test chain: every step's refusal, result and
//! transfers, every block's events in their order, the final rows and the
//! final queries.
//!
//! WHAT IS DIFFERENT FROM A STAGE 1 VECTOR (`vectors-2.md`, the model's
//! `vector2.rs`): `config.params` and `config.open` are set by `ex` before
//! the first step; steps of one `time` are of ONE block (a market's clock
//! steps once in a block time), and a block is numbered by its place among
//! the vector's times, from 1; the events of 8 to 17 stand among the
//! others in the fixed order; a take's result has `stopped` and
//! `surcharge`.
//!
//! TIME. The vector's second 0 is played at a whole day of the chain, so a
//! whole sample of the vector (every 300 s) is one of the chain. A time the
//! service says (`clockChanged.time`, `poolChanged.time`, `traded.time`,
//! `debtChanged.rateTime` and `.time`, the clock's `time` in a query) is the chain's: the vector's plus that day.
//!
//! EVENTS are out when their block is over: they are compared block by
//! block, in ORDER, against the expected events of the block's steps one
//! after the other.
//!
//! WHAT IS NOT PLAYED, each said by name when its test runs
//! ([`not_played`]): a vector that opens a part this build does not have,
//! one with an action of such a part, and one with a `setOpen` step (its
//! `openChanged` names the parts BUILT, 34 in the model that wrote the
//! vectors, 2 here). Of a played vector two final answers are not the
//! vector's: `config.built` is asked and held to this build's own figure,
//! and the exit queue's query is not asked (no such part here).

use super::bench::*;
use super::driver::{self, num, same, Run};
use super::events;
use crate::two;
use psibase::*;
use serde_json::{json, Value};

type R<T> = Result<T, String>;

const DAY: u32 = 86_400;

/// The actions of the parts this build has; and the person's own transfer
/// (not an action of `ex`: the second step of the way from a margin row to
/// the wallet, after `toSpot`).
const ACTIONS: [&str; 18] = [
    "toMargin",
    "toSpot",
    "tokens.transfer",
    "open",
    "createMarket",
    "enterPool",
    "inProportion",
    "enterInProportion",
    "exitPool",
    "placeLimit",
    "cancel",
    "cancelAll",
    "claim",
    "take",
    "poke",
    "setParams",
    "setMaxLevels",
    "setMinTake",
];

fn steps(v: &Value) -> &[Value] {
    v["steps"].as_array().map_or(&[], |a| a.as_slice())
}

/// THE PARTS A VECTOR OPENS, AS THIS BUILD PLAYS IT. A margin vector opens
/// the exit queue too (35), a part this build does not have. Where no step
/// of it leaves a pool, the queue's bit is HELD TO THIS BUILD: the vector
/// is played with the other parts open, and its test says so.
fn open_here(v: &Value) -> u32 {
    let open = v["config"].get("open").map_or(0, num) as u32;
    let queue = two::part::QUEUE & !two::part::BUILT;
    let margin = open & two::part::MARGIN != 0;
    let leaves = steps(v).iter().any(|s| s["action"] == "exitPool");
    if margin && !leaves {
        open & !queue
    } else {
        open
    }
}

/// Why this build does not play the vector; none: it plays it whole.
pub fn not_played(v: &Value) -> Option<String> {
    let open = v["config"].get("open").map_or(0, num) as u32;
    if open_here(v) & !two::part::BUILT != 0 {
        return Some(format!(
            "`config.open` is {open}: it opens a part this build does not have (built: {})",
            two::part::BUILT
        ));
    }
    for step in steps(v) {
        let action = step["action"].as_str().unwrap_or("");
        if action == "setOpen" {
            return Some(
                "a `setOpen` step: its `openChanged` names the parts built, which are the model's there".into(),
            );
        }
        if !ACTIONS.contains(&action) {
            return Some(format!(
                "the action `{action}` is of a part this build does not have"
            ));
        }
    }
    None
}

/// `config.params`: the defaults with the fields the vector states.
fn config_params(p: &Value) -> R<crate::MarginParams> {
    let mut all = events::params_json(&crate::MarginParams::defaults());
    for (name, v) in p.as_object().ok_or("`config.params` is not an object")? {
        if all.get(name).is_none() {
            return Err(format!(
                "`config.params.{name}`: no such figure in this build"
            ));
        }
        all[name] = v.clone();
    }
    let field = |name: &str| num(&all[name]) as u32;
    Ok(crate::MarginParams {
        speedPpm: field("speedPpm"),
        slowWindow: field("slowWindow"),
        exitRatePpm: field("exitRatePpm"),
        exitDay: field("exitDay"),
        exitGapCap: field("exitGapCap"),
        exitGenerationsMax: field("exitGenerationsMax"),
        surchargeCapPpm: field("surchargeCapPpm"),
        deviationFloorPpm: field("deviationFloorPpm"),
        openMarginPpm: field("openMarginPpm"),
        maintMarginPpm: field("maintMarginPpm"),
        penaltyPpm: field("penaltyPpm"),
        debtLimitPpm: field("debtLimitPpm"),
        stepCapPpm: field("stepCapPpm"),
        stepsMax: field("stepsMax"),
        minBorrow: field("minBorrow"),
        ratePeriod: field("ratePeriod"),
        rateGainPpm: field("rateGainPpm"),
        rateMaxStepPpm: field("rateMaxStepPpm"),
        rateTargetPpm: field("rateTargetPpm"),
        rateFloorPpm: field("rateFloorPpm"),
        rateCeilingPpm: field("rateCeilingPpm"),
        rateInitialPpm: field("rateInitialPpm"),
        rateCatchupMax: field("rateCatchupMax"),
        coverMin: field("coverMin"),
        chaseWindow: field("chaseWindow"),
        sweep: field("sweep"),
        roundingAtoms: field("roundingAtoms"),
        roundingDebt: field("roundingDebt"),
        collectMost: field("collectMost"),
    })
}

/// The chain's blocks the vector's steps were played in, each with its
/// place among them (the vector's own number of the block).
pub(super) type Places = std::collections::BTreeMap<u32, u32>;

/// A `seq` (block << 32 | the trade's number in it) as the vector writes
/// it: with the place of its block among the vector's blocks. (A covered
/// account's event says the number of a cover made in an earlier block.)
pub(super) fn seq_as_written(seq: u64, places: &Places) -> Value {
    match places.get(&((seq >> 32) as u32)) {
        Some(place) => json!(((*place as u64) << 32 | (seq & 0xffff_ffff)).to_string()),
        None => json!(seq.to_string()),
    }
}

/// An event of the chain as the vector writes it: its times the vector's,
/// its tokens by the vector's numbers, its `seq` by the block's place.
fn as_written(run: &Run, e: &Value, day: u32, places: &Places) -> Value {
    let mut e = e.clone();
    let back = |t: &mut Value| {
        let at = num(t);
        if at >= day as u64 {
            *t = json!(at - day as u64);
        }
    };
    match e["name"].as_str().unwrap_or("") {
        "marketCreated" => {
            for i in [1, 2, 4] {
                let t = &mut e["fields"][i];
                *t = json!(run.named(num(t) as u32));
            }
        }
        "traded" => {
            back(&mut e["fields"][8]);
            let seq = num(&e["fields"][9]);
            e["fields"][9] = seq_as_written(seq, places);
        }
        // A cover's own time and its number on the tape.
        "coverMade" => {
            back(&mut e["fields"][3]);
            let seq = num(&e["fields"][12]);
            e["fields"][12] = seq_as_written(seq, places);
        }
        "covered" => {
            back(&mut e["fields"][7]);
            let seq = num(&e["fields"][8]);
            e["fields"][8] = seq_as_written(seq, places);
        }
        "chaseChanged" => back(&mut e["fields"][4]),
        "poolChanged" => back(&mut e["fields"][6]),
        "clockChanged" => back(&mut e["fields"][2]),
        // The debt row's two times: `rateTime`, `time`.
        "debtChanged" => {
            back(&mut e["fields"][5]);
            back(&mut e["fields"][6]);
        }
        _ => {}
    }
    e
}

/// What the query service says a spot take with a vector's `args` would do
/// now: (base, quote, fee, surcharge).
fn quote_of_take(chain: &Chain, args: &Value) -> R<[u64; 4]> {
    // (A query's text takes a whole number up to 2^63 - 1. The vectors write "any price" as 2^64 - 1 to 1
    // or 1 to 2^64 - 1: asked as 2^63 - 1, which no trade of a vector comes near either.)
    let int = |v: &Value| num(v).min(i64::MAX as u64);
    let side = if num(&args["side"]) == 0 {
        "BUY"
    } else {
        "SELL"
    };
    let query = format!(
        "{{ public {{ quote(order: {{ market: {}, side: {side}, amount: {}, limit: {{ quote: {}, base: {} }}, kind: STANDARD }}, atLeast: {}) {{ base quote fee surcharge refused }} }} }}",
        num(&args["market"]),
        num(&args["amount"]),
        int(&args["worstPrice"]["quote"]),
        int(&args["worstPrice"]["base"]),
        num(&args["atLeast"]),
    );
    let said = super::queries::ask(chain, None, &query)?;
    let q = &said["public"]["quote"];
    if let Some(why) = q["refused"].as_str() {
        return Err(format!("refused `{why}`"));
    }
    Ok(["base", "quote", "fee", "surcharge"].map(|f| num(&q[f]) as u64))
}

/// THE MODEL'S PEOPLE UNDER CHAIN NAMES IN THE MODEL'S ORDER. Where two
/// people are equal in everything else the model takes them by NAME (the
/// collection hands over for "lender" before "taker"); a chain's table
/// lists accounts by their NUMBER, which is not the alphabet. So the
/// vector's people play under chain names whose account numbers stand in
/// the order of the vector's names: computed here from the numbers
/// themselves, never assumed. A vector whose own names are in that order
/// already is played as it is written. Answered: the vector with every
/// name of a person rewritten (the accounts, the funds, a step's sender,
/// an event's field, an address of a transfer or a row, a name a query
/// asks by), and who plays as whom.
fn in_model_order(vector: &Value) -> R<(Value, Vec<(String, String)>)> {
    let mut people: Vec<String> = vector["accounts"]
        .as_array()
        .map_or(&[][..], |a| a.as_slice())
        .iter()
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect();
    people.sort();
    let number = |name: &str| acct(name).value;
    if people.windows(2).all(|w| number(&w[0]) < number(&w[1])) {
        return Ok((vector.clone(), vec![]));
    }
    // A chain name of a person: his own with one or two letters before it.
    // Of all of them the one with the least number above the last person's.
    let letters: Vec<String> = (b'a'..=b'z').map(|c| (c as char).to_string()).collect();
    let mut before = letters.clone();
    for a in &letters {
        before.extend(letters.iter().map(|b| format!("{a}{b}")));
    }
    let (mut last, mut names) = (0u64, Vec::new());
    for name in &people {
        let next = before
            .iter()
            .map(|p| format!("{p}{name}"))
            // (A name the chain cannot write is not one; nor is another person's.)
            .filter(|c| acct(c).to_string() == *c)
            .filter(|c| !people.contains(c))
            .map(|c| (number(&c), c))
            .filter(|(n, _)| *n > last)
            .min();
        let (n, chain) = next.ok_or(format!(
            "no chain name for `{name}` with an account number above the last person's"
        ))?;
        last = n;
        names.push((name.clone(), chain));
    }
    fn renamed(v: &mut Value, names: &[(String, String)]) {
        let of = |name: &str| names.iter().find(|n| n.0 == name).map(|n| n.1.clone());
        match v {
            Value::String(s) => {
                if let Some(chain) = of(s) {
                    *s = chain;
                    return;
                }
                // An address: trustee.beneficiary.kind.tag.
                let parts: Vec<&str> = s.split('.').collect();
                let figure = |p: &&str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
                if parts.len() == 4 && parts[2..].iter().all(figure) {
                    let parts: Vec<String> = parts
                        .iter()
                        .map(|p| of(p).unwrap_or(p.to_string()))
                        .collect();
                    *s = parts.join(".");
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| renamed(x, names)),
            Value::Object(o) => o.values_mut().for_each(|x| renamed(x, names)),
            _ => {}
        }
    }
    let mut vector = vector.clone();
    for part in ["accounts", "funds", "steps", "final"] {
        if let Some(v) = vector.get_mut(part) {
            renamed(v, &names);
        }
    }
    // A name a final query asks by: in quotes in the query's text.
    let queries = vector.pointer_mut("/final/queries");
    for q in queries.and_then(|q| q.as_array_mut()).into_iter().flatten() {
        if let Some(text) = q["query"].as_str() {
            let mut text = text.to_string();
            for (name, chain) in &names {
                text = text.replace(&format!("\"{name}\""), &format!("\"{chain}\""));
            }
            q["query"] = json!(text);
        }
    }
    Ok((vector, names))
}

/// A chain set up for a vector, before its first step: its accounts and
/// funds, `config.params`, the parts it opens as this build plays it
/// ([`open_here`]). Answers the run and the day its times are counted from.
fn begun(chain: Chain, vector: &Value) -> R<(Run, u32)> {
    let mut run = driver::setup(chain, vector)?;
    if let Some(p) = vector["config"].get("params") {
        let params = config_params(p)?;
        if let Some(why) = run.b.set_params(EX, 0, params).refused {
            return Err(format!("setup: `config.params` is refused `{why}`"));
        }
    }
    let open = open_here(vector);
    if let Some(why) = run.b.set_open(EX, open).refused {
        return Err(format!("setup: setOpen({open}) is refused `{why}`"));
    }
    run.b.chain.start_block();
    events::taken(&run.b.chain);
    let day = (run.b.now() / DAY + 1) * DAY;
    run.b.held = true;
    Ok((run, day))
}

/// Plays one stage 2 vector on a fresh chain: the first difference, in words.
pub fn run(chain: Chain, vector: &Value) -> R<()> {
    if let Some(why) = not_played(vector) {
        return Err(format!("not a vector this build plays: {why}"));
    }
    let written = vector;
    let (vector, names) = in_model_order(vector)?;
    let vector = &vector;
    if !names.is_empty() {
        println!("stage 2 vector: the model takes equals by name, a chain by account number: its people play under chain names in the model's order: {names:?}");
    }
    let stated = vector["config"].get("open").map_or(0, num) as u32;
    let open = open_here(vector);
    if open != stated {
        println!("stage 2 vector: HELD TO THIS BUILD: `config.open` is {stated}, played with {open} (the exit queue is not built; no step of the vector leaves a pool)");
    }
    let (mut run, day) = begun(chain, vector)?;
    let all = steps(vector);
    // THE MODEL, PLAYED BESIDE THE CHAIN (a margin vector): what the query
    // service reads back of positions, their forced-cover lines and what
    // the pool can pay is held to the model's own reads where each block
    // begins and when the play is over (`reads`).
    let mut beside = match stated & two::part::MARGIN != 0 {
        true => Some(super::reads::Replay::new(written, &names)?),
        false => None,
    };
    // The dearest transaction of the play, by the tester's trace: (ns, step).
    let mut dearest = (0i64, 0usize);
    let (mut i, mut place) = (0, 0u32);
    let mut places = Places::new();
    while i < all.len() {
        // The block: every step of this time.
        let time = num(&all[i]["time"]) as u32;
        if i > 0 && time < num(&all[i - 1]["time"]) as u32 {
            return Err(format!("step {i}: the vector's time goes back"));
        }
        let count = all[i..]
            .iter()
            .take_while(|s| num(&s["time"]) as u32 == time)
            .count();
        place += 1;
        run.b
            .chain
            .start_block_at(BlockTime::from_ticks(day + time));
        let chain_block = run.b.block();
        places.insert(chain_block, place);
        if let Some(beside) = &mut beside {
            beside
                .check(&run, day, time, &places, false)
                .map_err(|e| format!("before step {i} (the block of time {time}): {e}"))?;
        }
        let mut expected: Vec<Value> = Vec::new();
        let first = i;
        let mut asked: Option<super::reads::Asked> = None;
        for (i, step) in all.iter().enumerate().skip(i).take(count) {
            let action = step["action"].as_str().unwrap();
            let sender = acct(step["sender"].as_str().unwrap());
            let at = |what: &str| format!("step {i} ({action} by {sender}): {what}");
            let expect = &step["expect"];
            let before = (expect["refused"].is_string() || action == "inProportion")
                .then(|| run.b.picture());
            let pool_before: Vec<(u32, u64, u128)> = run
                .b
                .markets()
                .iter()
                .map(|m| (m.id, run.b.pool(m.id)))
                .map(|(id, p)| (id, p.t, p.k))
                .collect();
            // THE QUERY SERVICE'S QUOTE of a spot take the vector says is done, asked in the take's own block
            // just before it: what it would trade, its fee and the surcharge in it are the vector's own
            // figures of the take. (Of the FIRST step of a block only: a query here answers from what the
            // last block left, at the open block's time; it does not see the block's earlier steps.)
            // A TAKE THAT MAKES A FORCED COVER FIRST AMONG THEM: its quote makes the covers first, on a
            // copy, and is what the take then trades.
            // (NOT of a take the vector says is a COLLECTION ONLY: it trades nothing, and a quote is
            // the trade with no payment made, which never comes to the most one action may collect.
            // What is asked before such a step is the line after it, `reads`, which says so.)
            let quoted = (action == "take"
                && i == first
                && num(&step["args"]["mode"]) == 0
                && expect["result"].is_object()
                && expect["result"]["collected"].is_null())
            .then(|| quote_of_take(&run.b.chain, &step["args"]));
            // THE LINE AFTER AN ACTION OF THE SENDER'S OWN, asked before the first step of a block
            // (`reads`): the refusal the step then gets, or the line the model's own read says.
            if let (Some(beside), true) = (&mut beside, i == first) {
                asked = beside
                    .line_after(&run, day, time, &steps(written)[i], sender)
                    .map_err(|e| at(&e))?;
            }
            let done = run.play(sender, action, &step["args"]);
            if run.b.last_ns > dearest.0 {
                dearest = (run.b.last_ns, i);
            }
            if let Some(beside) = &mut beside {
                beside.step(&steps(written)[i]).map_err(|e| at(&e))?;
            }
            if done.refused.is_some() || count != 1 {
                if let (Some(beside), Some(asked)) = (&beside, asked.take()) {
                    beside.unread(asked).map_err(|e| at(&e))?;
                }
            }
            if let (Some(quoted), None) = (quoted, &done.refused) {
                let r = &expect["result"];
                let stated = ["base", "quote", "fee", "surcharge"].map(|f| num(&r[f]) as u64);
                match quoted {
                    Ok(quoted) if quoted == stated => {}
                    Ok(quoted) => {
                        return Err(at(&format!(
                            "the query service quotes {quoted:?} (base, quote, fee, surcharge), the vector's take does {stated:?}"
                        )))
                    }
                    Err(why) => return Err(at(&format!("the quote of the take: {why}"))),
                }
            }
            match (
                expect.get("refused").and_then(|r| r.as_str()),
                &done.refused,
            ) {
                (Some(want), Some(got)) => {
                    if want != got {
                        return Err(at(&format!("refused `{got}`, expected `{want}`")));
                    }
                    if Some(run.b.picture()) != before {
                        return Err(at("a refused action changed something"));
                    }
                    if expect["events"].as_array().is_some_and(|e| !e.is_empty()) {
                        return Err(at("the vector states events of a refused step"));
                    }
                    continue;
                }
                (Some(want), None) => {
                    return Err(at(&format!("succeeded, expected the refusal `{want}`")))
                }
                (None, Some(got)) => {
                    return Err(at(&format!("refused `{got}`, expected to succeed")))
                }
                (None, None) => {}
            }
            if action == "inProportion" && Some(run.b.picture()) != before {
                return Err(at("a read changed something"));
            }
            if action == "createMarket" {
                // The vector's number of the market's share token is in its
                // `marketCreated`.
                let made = run.b.market(num(&done.result) as u32).share_token;
                let named = expect["events"]
                    .as_array()
                    .and_then(|e| e.iter().find(|e| e["name"] == "marketCreated"))
                    .map(|e| num(&e["fields"][4]))
                    .ok_or(at("the vector states no `marketCreated`"))?;
                run.names.push((named, made));
            }
            let want = expect.get("result").ok_or(at("no `result` is stated"))?;
            // A vector written before margin states neither `borrowed`
            // nor `repaid`: mode 0 borrows nothing.
            let mut done = done;
            if want.is_object() && want.get("borrowed").is_none() {
                if let Some(o) = done.result.as_object_mut() {
                    for name in ["borrowed", "repaid"] {
                        if o.remove(name).is_some_and(|s| num(&s) != 0) {
                            return Err(at(&format!("`{name}`, and the vector states none")));
                        }
                    }
                }
            }
            // A vector states `covers` only where the action made some.
            if want.is_object() && want.get("covers").is_none() {
                if let Some(o) = done.result.as_object_mut() {
                    if o.remove("covers").is_some_and(|s| num(&s) != 0) {
                        return Err(at("`covers`, and the vector states none"));
                    }
                }
            }
            if !same(want, &done.result) {
                return Err(at(&format!("result {}, expected {want}", done.result)));
            }
            let want = expect["transfers"]
                .as_array()
                .ok_or(at("no `transfers` are stated"))?;
            let got: Vec<Value> = done
                .sent
                .iter()
                .map(|s| {
                    let mut data = s.data.clone();
                    if let Some(t) = data.get("t").map(num) {
                        data["t"] = seq_as_written(t, &places);
                    }
                    json!({ "token": run.named(s.token), "from": address_text(&s.from), "to": address_text(&s.to), "amount": s.amount, "data": data, "memo": s.memo })
                })
                .collect();
            if want.len() != got.len() {
                return Err(at(&format!(
                    "{} transfers, expected {}: {}",
                    got.len(),
                    want.len(),
                    Value::Array(got)
                )));
            }
            for (n, (w, g)) in want.iter().zip(&got).enumerate() {
                // The memo is compared where the vector states one.
                let mut g = g.clone();
                if w.get("memo").is_none() {
                    g.as_object_mut().unwrap().remove("memo");
                }
                if !same(w, &g) {
                    return Err(at(&format!("transfer {n} is {g}, expected {w}")));
                }
            }
            expected.extend(
                expect["events"]
                    .as_array()
                    .ok_or(at("no `events` are stated"))?
                    .iter()
                    .cloned(),
            );
            let mut faults = run.b.audit();
            faults.extend(Bench::s1(sender, &done));
            for (id, shares, was) in pool_before {
                let p = run.b.pool(id);
                if p.t == shares && p.k != was {
                    faults.push(format!(
                        "I6 market {id}: the kept product moved with the shares unchanged"
                    ));
                }
            }
            if !faults.is_empty() {
                return Err(at(&format!("the audit: {faults:#?}")));
            }
        }
        // The block is over: its events, in the order they were sent.
        run.b.chain.finish_block();
        let said: Vec<Value> = events::taken(&run.b.chain)
            .iter()
            .map(|e| as_written(&run, e, day, &places))
            .collect();
        let last = i + count - 1;
        if said.len() != expected.len() {
            return Err(format!(
                "steps {i} to {last} (the block of time {time}): {} events, expected {}: {}",
                said.len(),
                expected.len(),
                Value::Array(said)
            ));
        }
        for (n, (w, g)) in expected.iter().zip(&said).enumerate() {
            if !same(w, g) {
                return Err(format!(
                    "steps {i} to {last} (the block of time {time}): event {n} is {g}, expected {w}"
                ));
            }
        }
        // The one action of the block is really done and its block is
        // over: the line said before it is the line of the state it left,
        // and the sender's line read now, a second on, is that state's.
        if let (Some(beside), Some(asked)) = (&mut beside, &asked) {
            beside
                .line_then(&run, day, time, asked)
                .map_err(|e| format!("step {i} (the block of time {time}): {e}"))?;
        }
        i += count;
    }
    run.b.chain.start_block();
    if let Some(beside) = &mut beside {
        let time = run.b.now().saturating_sub(day);
        beside
            .check(&run, day, time, &places, true)
            .map_err(|e| format!("final: {e}"))?;
        beside.shown().map_err(|e| format!("final: {e}"))?;
        println!("stage 2 vector: {}", beside.said());
    }
    for row in vector["final"]["rows"]
        .as_array()
        .map_or(&[][..], |a| a.as_slice())
    {
        let address = address_of(row["address"].as_str().unwrap());
        let has = run.row(&address, run.token(driver::arg(row, "token")));
        if has != driver::arg(row, "amount") {
            return Err(format!(
                "final: {} holds {has} of token {}, expected {}",
                row["address"], row["token"], row["amount"]
            ));
        }
    }
    // The index service is read one block late: a block first.
    run.b.held = false;
    run.b.chain.start_block();
    for q in vector["final"]["queries"]
        .as_array()
        .map_or(&[][..], |a| a.as_slice())
    {
        let query = q["query"].as_str().unwrap();
        // The exit queue is a part this build does not have: not asked.
        if query.contains("{ queue {") {
            println!("stage 2 vector: HELD TO THIS BUILD: the query `{query}` is not asked (the exit queue is not built)");
            continue;
        }
        let mut got = super::queries::ask(
            &run.b.chain,
            super::queries::user_of(query),
            &format!("{{ {query} }}"),
        )
        .map_err(|e| format!("final: the query {query}: {e}"))?;
        let mut want = q["answer"].clone();
        // The parts BUILT are this build's own, not the model's.
        if let Some(built) = want.pointer_mut("/public/config/built") {
            println!(
                "stage 2 vector: HELD TO THIS BUILD: `config.built` is {} here, the vector says {built}",
                two::part::BUILT
            );
            *built = json!(two::part::BUILT);
        }
        if let Some(said) = want.pointer_mut("/public/config/open") {
            if num(said) as u32 != open {
                println!("stage 2 vector: HELD TO THIS BUILD: `config.open` is {open} here, the vector says {said}");
                *said = json!(open);
            }
        }
        // The clock's time is the chain's; so is the time of a no-chase row.
        let back = |t: &mut Value| {
            let at = num(t);
            if at >= day as u64 {
                *t = json!(at - day as u64);
            }
        };
        if let Some(t) = got.pointer_mut("/public/market/clock/time") {
            back(t);
        }
        let rows = got.pointer_mut("/public/market/chase");
        for row in rows.and_then(|c| c.as_array_mut()).into_iter().flatten() {
            back(&mut row["since"]);
        }
        if !same(&want, &got) {
            return Err(format!(
                "final: the query {query} answers {got}, expected {want}"
            ));
        }
    }
    // Margin: what is read back, held to the file's own events and steps.
    if stated & two::part::MARGIN != 0 {
        super::margin_reads::check(&run, vector, day)?;
    }
    if let Some(step) = all.get(dearest.1) {
        println!(
            "stage 2 vector: MEASURE: the dearest transaction of {} is step {} ({}): {} ns by the trace",
            all.len(),
            dearest.1,
            step["action"].as_str().unwrap_or(""),
            dearest.0
        );
    }
    Ok(())
}

fn file(name: &str) -> Value {
    let path = format!("{}/{name}.vec.json", driver::folder("vectors/stage2"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// THE VECTORS THIS BUILD PLAYS, by name: a file that is missing fails,
/// and a file nobody listed must be one [`not_played`] refuses.
const PLAYED: [&str; 76] = [
    "margin-buy-borrows",
    "margin-lent-out",
    "margin-order-fetches",
    "margin-pool-before-trade",
    "margin-far-atom-ratio",
    "margin-far-near-one",
    "margin-interest-share",
    "margin-loan-refusals",
    "margin-order",
    "margin-rate",
    "margin-sell-borrows",
    "rate-at-the-debt-limit-over-the-ceiling",
    "rate-over-a-lowered-ceiling",
    "rate-step-in-the-action-that-moves-the-bound",
    "rate-under-a-raised-floor",
    "band-beyond-toward",
    "band-edge",
    "band-enter-and-order",
    "band-follows-average",
    "band-level-beyond",
    "band-level-past-stop",
    "band-speed-zero",
    "clock-average",
    "clock-first-sample",
    "clock-gaps",
    "grid-closed",
    "grid-far",
    "grid-from-the-average",
    "params-bad-each",
    "params-set",
    "proportion-enter-band-edge",
    "stopped-level-limit",
    "stopped-level-limit-enough",
    "surcharge-buy",
    "surcharge-cap",
    "surcharge-cap-under-fee",
    "surcharge-enter-conversion",
    "surcharge-enter-hand-over",
    "surcharge-fee-over-cap",
    "surcharge-hand-over",
    "surcharge-hand-over-bid",
    "surcharge-pot-shares",
    "surcharge-sell",
    "cover-stream-crossing",
    "cover-stream-groups",
    "cover-stream-whole-ask",
    "chase-again",
    "chase-back-after",
    "chase-back-far",
    "chase-back-inside",
    "cover-collect-for-payment",
    "cover-deposit-after-covers",
    "cover-filing-written-ratio",
    "cover-limit-rest-from-pool",
    "cover-payment-after-covers",
    "cover-stream-bid",
    "cover-withdrawal-after-covers",
    "cover-stream-falling",
    "cover-stream-interest",
    "cover-stream-loan",
    "cover-stream-orders",
    "cover-stream-quiet",
    "cover-stream-rising",
    "play-fast",
    "play-interest",
    "play-long",
    "play-sale-10",
    "play-sale-10-hourly",
    "play-sale-1p5",
    "play-sale-1p5-hourly",
    "play-sale-3p6",
    "play-sale-3p6-hourly",
    "play-sale-limit",
    "play-sale-limit-hourly",
    "play-short",
    "play-three",
];

/// One file of the folder (the build lists them: `service/build.rs`).
fn play(name: &str) {
    let vector = file(name);
    if !PLAYED.contains(&name) {
        let why = not_played(&vector)
            .unwrap_or_else(|| panic!("stage 2 vector {name} is not listed and would play"));
        println!("stage 2 vector {name}: NOT PLAYED: {why}");
        return;
    }
    if let Err(why) = run(driver::fresh_chain(), &vector) {
        panic!("stage 2 vector {name}: {why}");
    }
}

/// THE PACKAGE'S OWN STAGE 2 VECTORS (`tests/vectors-2`, one test each:
/// `own2_<name>`), for what no shared vector reaches. Their INPUTS are the
/// service's builder's; every `expect` and `final` in them is written by
/// the model's own writer (`ex-vec write`), never by hand: the model is
/// the reference of these as of the shared ones. Each is played whole: one
/// this build cannot play fails.
fn play_own(name: &str) {
    let path = format!("{}/{name}.vec.json", driver::folder("tests/vectors-2"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let vector: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    if let Err(why) = run(driver::fresh_chain(), &vector) {
        panic!("own stage 2 vector {name}: {why}");
    }
}

/// A PAYMENT THAT SETTLES ITS SENDER FOR A COVER SAYS THE INTEREST OF THE
/// PAYMENT ALONE. A history line's `interest` is what was paid back less
/// what the principal fell by. A cover since the payer's last act has
/// taken his principal down already; that fall is the cover's, not the
/// payment's. The file does not state his principal between the two, so
/// the reads' test cannot hold that line's `interest` to the file. Here
/// it is held another way, on two chains that play
/// `cover-payment-after-covers` up to its first payment by one who was
/// covered and not yet settled. Two are behind there, and an action
/// settles one of them before anything of its own (`sweep` 1), the first
/// in the collection's order. The payer here is the OTHER one: no
/// collection of his payment's reaches him, his own act settles him. On
/// one chain others' pokes settle both first, and his payment is then an
/// ordinary one. On the other his payment settles him itself. The same
/// payment: the same line.
#[test]
fn a_payment_that_settles_its_sender_says_its_own_interest() {
    let (vector, _) = in_model_order(&file("cover-payment-after-covers")).unwrap();
    let all = steps(&vector);
    let states = |step: &Value, list: &str, f: &dyn Fn(&Value) -> bool| {
        let rows = step["expect"][list].as_array();
        rows.is_some_and(|l| l.iter().any(f))
    };
    // The file's first step that settles its sender for a cover and pays back.
    let at = all
        .iter()
        .position(|s| {
            states(s, "events", &|e| {
                e["name"] == "covered" && e["fields"][0] == s["sender"]
            }) && states(s, "transfers", &|t| t["data"]["w"] == "repay")
        })
        .expect("the file has a payment that settles its sender");
    // The one that step's own collection settles, and the next one behind.
    let first = all[at]["sender"].as_str().unwrap();
    let next = all[at..].iter().find_map(|s| {
        let said = s["expect"]["events"].as_array()?;
        let behind = |e: &&Value| e["name"] == "covered" && e["fields"][0] != first;
        said.iter().find(behind)?["fields"][0].as_str()
    });
    let first = acct(first);
    let payer = acct(next.expect("the file settles a second one after that step"));
    let other = acct(all[0]["sender"].as_str().unwrap());
    assert!(payer != other && first != other && payer != first);
    let (market, token) = (&all[at]["args"]["market"], &all[at]["args"]["token"]);
    let payment = json!({ "market": market, "token": token, "amount": "10000" });
    // How many times an action settled an account: the transfers a cover
    // is owed out of its own margin row.
    let covers_of = |done: &Done, who: AccountNumber| {
        let row = format!("ex.{who}.17.{}", num(market));
        let settles = |t: &&Sent| t.data["w"] == "cover" && address_text(&t.from) == row;
        done.sent.iter().filter(settles).count()
    };
    let covers = |done: &Done| covers_of(done, payer);
    // The payer's line of the payment; whether the payment settled him, and
    // whether its collection settled the first.
    let line = |settled_first: bool| -> (Value, usize, usize) {
        let (mut run, day) = begun(driver::fresh_chain(), &vector).unwrap();
        let mut block = None;
        for step in &all[..=at] {
            let time = num(&step["time"]) as u32;
            if block != Some(time) {
                if block.is_some() {
                    run.b.chain.finish_block();
                }
                run.b
                    .chain
                    .start_block_at(BlockTime::from_ticks(day + time));
                block = Some(time);
            }
            if std::ptr::eq(step, &all[at]) {
                break;
            }
            let sender = acct(step["sender"].as_str().unwrap());
            let done = run.play(sender, step["action"].as_str().unwrap(), &step["args"]);
            let refused = step["expect"]["refused"].is_string();
            assert_eq!(done.refused.is_some(), refused, "{}", step["action"]);
        }
        if settled_first {
            // Pokes settle those behind, a few an action: until it is him.
            let mut settled = 0;
            for _ in 0..4 {
                if settled == 0 {
                    let poke = run.play(other, "poke", &json!({ "market": market }));
                    assert_eq!(poke.refused, None);
                    settled += covers(&poke);
                }
            }
            assert_eq!(settled, 1, "another's poke settles the payer");
        }
        let paid = run.play(payer, "toMargin", &payment);
        assert_eq!(paid.refused, None);
        let settled = (covers(&paid), covers_of(&paid, first));
        run.b.chain.finish_block();
        run.b.chain.start_block();
        let query = format!(
            "{{ me(user: \"{payer}\") {{ history(last: 1) {{ {} }} }} }}",
            super::margin_reads::LINE
        );
        let said = super::queries::ask(&run.b.chain, Some(payer), &query).unwrap();
        (said["me"]["history"][0].clone(), settled.0, settled.1)
    };
    let (before, by_poke, _) = line(true);
    let (itself, by_payment, collected) = line(false);
    // The twin is the one meant: the pokes settled him, or his payment did;
    // and his payment's collection settled the first, not him.
    assert_eq!((by_poke, by_payment, collected), (0, 1, 1));
    assert_eq!(num(&before["repaid"]), 10_000, "{before}");
    assert!(num(&before["interest"]) > 0, "{before}");
    assert_eq!(itself, before);
}

/// The listed files are there, and this build plays each.
#[test]
fn the_listed_vectors_are_there_and_played() {
    for name in PLAYED {
        assert_eq!(not_played(&file(name)), None, "{name}");
    }
}

/// A DRY RUN (`quote`, `entry`) IS MADE AT THE TIME OF THE BLOCK IT ANSWERS
/// AT: the market's clock is stepped to that time in memory first, as the
/// action's own step would. `surcharge-buy`: bob's buys at 1,001 leave the
/// pool far over the average, where a buy pays a surcharge; nothing happens
/// for ten minutes; at 1,601 the vector's buy of 1,000,000 base pays the
/// fee alone (100,723,932 and 100,825 on top), because the average has
/// followed the pool. Here a quiet block passes at 1,601 and the query is
/// asked: `quote` says the vector's figures of that buy, and `entry` says
/// what `enterPool` then does in the next block.
/// (Planted: a dry run reads the clock as the last action left it.)
#[test]
fn a_dry_run_is_made_at_the_time_of_the_block_it_answers_at() {
    let vector = file("surcharge-buy");
    let mut run = driver::setup(driver::fresh_chain(), &vector).unwrap();
    assert_eq!(run.b.set_open(EX, two::part::BAND).refused, None);
    run.b.chain.start_block();
    let day = (run.b.now() / DAY + 1) * DAY;
    let all = steps(&vector);
    run.b.held = true;
    for (time, played) in [(1000, 0..1), (1001, 1..4)] {
        run.b
            .chain
            .start_block_at(BlockTime::from_ticks(day + time));
        for step in &all[played] {
            let sender = acct(step["sender"].as_str().unwrap());
            let done = run.play(sender, step["action"].as_str().unwrap(), &step["args"]);
            assert_eq!(done.refused, None);
        }
        run.b.chain.finish_block();
    }
    // Ten minutes in which nothing names the market, then a block.
    run.b
        .chain
        .start_block_at(BlockTime::from_ticks(day + 1601));
    run.b.chain.finish_block();
    let pairs = "{ base quote }";
    let said = super::queries::ask(
        &run.b.chain,
        None,
        &format!("{{ public {{ quote(order: {{ market: 1, side: BUY, amount: 1000000, limit: {{ quote: 1000000, base: 1 }} }}, atLeast: 0) {{ base quote fee refused }} entry(market: 1, base: 0, quote: 100000000) {{ shares fee levels refused sold {pairs} bought {pairs} paidIn {pairs} returned {pairs} }} }} }}"),
    )
    .unwrap();
    let (q, e) = (&said["public"]["quote"], &said["public"]["entry"]);
    // The vector's own buy at 1,601 (its step 4).
    let stated = &all[4]["expect"]["result"];
    assert_eq!(num(&all[4]["time"]), 1601);
    assert_eq!(q["refused"], Value::Null, "{q}");
    for figure in ["base", "quote", "fee"] {
        assert!(
            same(&stated[figure], &q[figure]),
            "{figure}: {q}, the vector {stated}"
        );
    }
    // The entry: what the action does in the next block.
    assert_eq!(e["refused"], Value::Null, "{e}");
    run.b
        .chain
        .start_block_at(BlockTime::from_ticks(day + 1602));
    let done = run.play(
        acct("bob"),
        "enterPool",
        &json!({ "market": 1, "base": "0", "quote": "100000000", "atLeast": "0" }),
    );
    assert_eq!(done.refused, None);
    run.b.chain.finish_block();
    for figure in [
        "shares", "sold", "bought", "fee", "paidIn", "returned", "levels",
    ] {
        assert!(
            same(&done.result[figure], &e[figure]),
            "{figure}: the entry said {e}, the action did {}",
            done.result
        );
    }
    assert!(num(&e["bought"]["base"]) > 0, "no conversion: {e}");
}

/// THE DEAREST TAKE, MEASURED (lines `MEASURE`; nothing is bounded here).
/// A pool leg ends at every band's end, so a take makes at most one pool
/// leg a band and one leg a level; the model's `clock::schedule` runs its
/// loop once a take, until the rate reaches the cap. Its own bound is
/// 4,096; the rule's is 100, because 24 deviations out (band 100) the
/// surcharge IS the cap whatever the fee. With a fee of 0 the rate is 0 up
/// to there, so the loop runs the 100 and there are two bands. With the
/// least fee (1 ppm) and the highest cap (500,000) there are the most
/// bands. One market for each case, the same
/// pool, a buy of a twentieth of the base reserve, the speed limit off
/// (`speedPpm` 0) so that the pool leg crosses every band; then the same
/// with asks resting on the way. Each take is timed by the tester's trace.
#[test]
fn the_dearest_take_is_measured() {
    use ex_model::clock;
    let vector = file("band-level-beyond");
    let (alice, bob, carol) = (acct("alice"), acct("bob"), acct("carol"));
    let mut run = driver::setup(driver::fresh_chain(), &vector).unwrap();
    let wide = crate::MarginParams {
        speedPpm: 0,
        surchargeCapPpm: 500_000,
        ..crate::MarginParams::defaults()
    };
    // (the name, the parts open, the fee, the market's figures). The first
    // is played to warm the chain and is not a figure.
    let cases: [(&str, u32, u32, Option<crate::MarginParams>); 7] = [
        ("(the first take of the chain, not a figure)", 0, 999, None),
        ("closed, fee 1000", 0, 1000, None),
        ("open, fee 1000, defaults", two::part::BAND, 1002, None),
        (
            "open, fee 1000, cap 500000, no limit",
            two::part::BAND,
            1003,
            Some(wide),
        ),
        (
            "open, fee 0, cap 500000, no limit",
            two::part::BAND,
            0,
            Some(wide),
        ),
        (
            "open, fee 1, cap 500000, no limit",
            two::part::BAND,
            1,
            Some(wide),
        ),
        (
            "open, fee 100000, cap 500000, no limit",
            two::part::BAND,
            100_000,
            Some(wide),
        ),
    ];
    for (asks, (n, (name, open, fee, params))) in [0u32, 32]
        .into_iter()
        .flat_map(|asks| cases.into_iter().enumerate().map(move |c| (asks, c)))
    {
        // A chain for the takes with no ask resting, one for those with.
        if n == 0 {
            run = driver::setup(driver::fresh_chain(), &vector).unwrap();
        }
        let (base, quote) = (run.token(1), run.token(2));
        let market = n as u32 + 1;
        assert_eq!(run.b.set_open(EX, open).refused, None);
        run.b
            .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, fee)
            .ok();
        if let Some(p) = params {
            assert_eq!(run.b.set_params(EX, market, p).refused, None);
        }
        // Asks of 100,000 base each on the way, at eighths of a quote from
        // 100.5 up: the first `asks` of them the grid takes.
        let mut resting = 0;
        for i in 0..80 {
            if resting == asks {
                break;
            }
            let placed = run.b.place_limit(
                carol,
                crate::OrderInput {
                    market,
                    mode: 0,
                    side: 1,
                    amount: 100_000,
                    limit: crate::Ratio {
                        quote: 804 + i as u64,
                        base: 8,
                    },
                    kind: 1,
                },
            );
            resting += placed.refused.is_none() as u32;
        }
        // The schedule the take will work out, and how often its loop runs.
        let (p, c) = (run.b.pool(market), run.b.clock(market).unwrap());
        let figures = run
            .b
            .params(market)
            .unwrap_or(crate::MarginParams::defaults());
        let one = two::one_deviation(&c, &figures);
        let cap = figures.surchargeCapPpm;
        let bands = clock::schedule(p.k, c.slow, one, (fee, cap, 0), false)
            .bands
            .len();
        let loops = (0..4096u64)
            .position(|j| clock::rate(fee, j + 1, cap) >= (cap as u64).min(500_000))
            .map_or(4096, |j| j + 1);
        let done = run.b.take(
            bob,
            market,
            0,
            0,
            50_000_000,
            crate::Ratio {
                quote: u64::MAX,
                base: 1,
            },
            0,
        );
        assert_eq!(done.refused, None, "{name}");
        println!(
            "MEASURE take, {name}: {} ns by the trace; schedule loop {loops} (where open), bands {bands}, asks resting {resting}; answer {}",
            run.b.last_ns, done.result
        );
    }
}

// One test per file of `vectors/stage2`: `stage2_<name>`; and one per file
// of the package's own `tests/vectors-2`: `own2_<name>`.
include!(concat!(env!("OUT_DIR"), "/stage2_tests.rs"));
