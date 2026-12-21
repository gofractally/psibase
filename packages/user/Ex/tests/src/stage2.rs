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
//! the clock's `time` in a query) is the chain's: the vector's plus that day.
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

/// The actions of the parts this build has.
const ACTIONS: [&str; 15] = [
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

/// Why this build does not play the vector; none: it plays it whole.
pub fn not_played(v: &Value) -> Option<String> {
    let open = v["config"].get("open").map_or(0, num) as u32;
    if open & !two::part::BUILT != 0 {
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
    })
}

/// A `seq` (block << 32 | the trade's number in it) of the chain's block
/// `chain_block` as the vector writes it: with the block's place.
fn seq_as_written(seq: u64, chain_block: u32, place: u32) -> Value {
    if seq >> 32 == chain_block as u64 {
        json!(((place as u64) << 32 | (seq & 0xffff_ffff)).to_string())
    } else {
        json!(seq.to_string())
    }
}

/// An event of the chain as the vector writes it: its times the vector's,
/// its tokens by the vector's numbers, its `seq` by the block's place.
fn as_written(run: &Run, e: &Value, day: u32, chain_block: u32, place: u32) -> Value {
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
            e["fields"][9] = seq_as_written(seq, chain_block, place);
        }
        "poolChanged" => back(&mut e["fields"][6]),
        "clockChanged" => back(&mut e["fields"][2]),
        _ => {}
    }
    e
}

/// Plays one stage 2 vector on a fresh chain: the first difference, in words.
pub fn run(chain: Chain, vector: &Value) -> R<()> {
    if let Some(why) = not_played(vector) {
        return Err(format!("not a vector this build plays: {why}"));
    }
    let mut run = driver::setup(chain, vector)?;
    if let Some(p) = vector["config"].get("params") {
        let params = config_params(p)?;
        if let Some(why) = run.b.set_params(EX, 0, params).refused {
            return Err(format!("setup: `config.params` is refused `{why}`"));
        }
    }
    let open = vector["config"].get("open").map_or(0, num) as u32;
    if let Some(why) = run.b.set_open(EX, open).refused {
        return Err(format!("setup: setOpen({open}) is refused `{why}`"));
    }
    run.b.chain.start_block();
    events::taken(&run.b.chain);
    let day = (run.b.now() / DAY + 1) * DAY;
    run.b.held = true;
    let all = steps(vector);
    let (mut i, mut place) = (0, 0u32);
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
        let mut expected: Vec<Value> = Vec::new();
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
            let done = run.play(sender, action, &step["args"]);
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
                        data["t"] = seq_as_written(t, chain_block, place);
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
            .map(|e| as_written(&run, e, day, chain_block, place))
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
        i += count;
    }
    run.b.chain.start_block();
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
        // The clock's time is the chain's.
        if let Some(t) = got.pointer_mut("/public/market/clock/time") {
            let at = num(t);
            if at >= day as u64 {
                *t = json!(at - day as u64);
            }
        }
        if !same(&want, &got) {
            return Err(format!(
                "final: the query {query} answers {got}, expected {want}"
            ));
        }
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
const PLAYED: [&str; 24] = [
    "band-beyond-toward",
    "band-edge",
    "band-enter-and-order",
    "band-follows-average",
    "band-level-beyond",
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
    "surcharge-buy",
    "surcharge-cap",
    "surcharge-enter-conversion",
    "surcharge-enter-hand-over",
    "surcharge-fee-over-cap",
    "surcharge-hand-over",
    "surcharge-hand-over-bid",
    "surcharge-pot-shares",
    "surcharge-sell",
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

/// The listed files are there, and this build plays each.
#[test]
fn the_listed_vectors_are_there_and_played() {
    for name in PLAYED {
        assert_eq!(not_played(&file(name)), None, "{name}");
    }
}

/// The head and the first steps of `band-level-beyond` with carol's ask
/// moved to `limit` (quote for 8 base) and bob's take of 40,000,000 base in
/// market 1: the take's answer. `open`: the parts open.
fn take_past_an_ask_at(open: u32, asks: &[u64], max_levels: Option<u32>) -> Value {
    let vector = file("band-level-beyond");
    let mut run = driver::setup(driver::fresh_chain(), &vector).unwrap();
    assert_eq!(run.b.set_open(EX, open).refused, None);
    if let Some(n) = max_levels {
        assert_eq!(run.b.set_max_levels(EX, n).refused, None);
    }
    run.b.chain.start_block();
    let day = (run.b.now() / DAY + 1) * DAY;
    let all = steps(&vector);
    run.b.held = true;
    let play = |run: &mut Run, time: u32, step: &Value, args: &Value| {
        run.b
            .chain
            .start_block_at(BlockTime::from_ticks(day + time));
        let sender = acct(step["sender"].as_str().unwrap());
        let done = run.play(sender, step["action"].as_str().unwrap(), args);
        assert_eq!(done.refused, None, "{}", step["action"]);
        run.b.chain.finish_block();
        done.result
    };
    play(&mut run, 1000, &all[0], &all[0]["args"]);
    for (n, quote) in asks.iter().enumerate() {
        let mut args = all[2]["args"].clone();
        args["order"]["limit"]["quote"] = json!(quote.to_string());
        play(&mut run, 1001 + n as u32, &all[2], &args);
    }
    play(&mut run, 1003, &all[4], &all[4]["args"])
}

/// A LEVEL FAR BEYOND THE POOL'S STOP IS TAKEN WITH THE POOL AT ITS STOP.
/// The pool of `band-beyond-toward` and its take (40,000,000 base, a pool
/// of 1,000,000,000 and 100,000,000,000 at 1,000 ppm): the vector states
/// what the pool gives up to its stop, 24,688,797 base for 2,531,376,354
/// quote, 61,303,008 on top, 58,710,334 of it surcharge. Here an ask of
/// 5,000,000 base rests at 110 (880 for 8), ten per cent over the average
/// and past anything the pool reaches: the take gets the pool's part, then
/// the whole level at its own price (550,000,000 quote and the market's fee
/// on top of it, `ceil(550,000,000 * 1,000 / 999,000)`, 550,551), and what
/// is left is returned, `stopped` 3.
/// (Planted: the level leg is not made once the limit cut the pool leg.)
#[test]
fn a_level_beyond_the_pools_stop_is_taken_with_the_pool_at_its_stop() {
    let got = take_past_an_ask_at(two::part::BAND, &[880], None);
    let want = json!({
        "base": 24_688_797u64 + 5_000_000,
        "quote": 2_531_376_354u64 + 550_000_000,
        "fee": 61_303_008u64 + 550_551,
        "levels": 1,
        "stopped": 3,
        "surcharge": 58_710_334u64,
    });
    assert!(same(&want, &got), "{got}, expected {want}");
}

/// A TAKE THE LEVEL LIMIT ENDS SAYS SO (`stopped` 1). The protections
/// closed, two asks of 5,000,000 base at 101 and 102, at most two levels a
/// take: a buy of 40,000,000 base fills both levels and the pool up to
/// each, stops with base left, and says 1. With the usual 32 levels the
/// same take fills whole and says 0.
/// (Planted: such a take says nothing stopped it.)
#[test]
fn a_take_the_level_limit_ends_says_so() {
    let cut = take_past_an_ask_at(0, &[808, 816], Some(2));
    assert_eq!((num(&cut["levels"]), num(&cut["stopped"])), (2, 1), "{cut}");
    assert!(num(&cut["base"]) < 40_000_000, "{cut}");
    let whole = take_past_an_ask_at(0, &[808, 816], None);
    assert_eq!(
        (
            num(&whole["base"]),
            num(&whole["levels"]),
            num(&whole["stopped"])
        ),
        (40_000_000, 2, 0),
        "{whole}"
    );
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

// One test per file of `vectors/stage2`: `stage2_<name>`.
include!(concat!(env!("OUT_DIR"), "/stage2_tests.rs"));
