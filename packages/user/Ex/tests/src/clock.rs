//! THE CLOCK of a market on a test chain: its row, `poke`, the parts that
//! are open (`setOpen`) and a market's figures (`setParams`).
//!
//! WHERE THE EXPECTED FIGURES COME FROM. The clock's figures after every
//! step of `vectors/tested/tested-limit-buy` and `tested-limit-sell` are
//! the TESTED model's (the files' `clock`). Those of
//! `vectors/stage2/clock-first-sample` are that vector's events. The
//! refusals and their order are the declared ones (rules 19, 20, 21).
//!
//! OF THE TWO LIMIT FILES ONLY THE FIRST STEP IS PLAYED HERE, the market's
//! creation: its clock as the tested model has it at a whole sample. This
//! build has the clock and not yet the speed limit, and from the second
//! step on the tested model's pool stands ON its limit, where no take of a
//! build without the limit leaves a pool (a take of the base the tested
//! model filled ends 26 quote atoms short of it), so every later figure of
//! the clock would be of another pool. (The files whole, every figure:
//! `tested.rs`, when the limit is built.)
//!
//! Steps of one vector second are of ONE block (`Bench::held`): a
//! market's clock steps once in a block time.

use super::bench::*;
use super::driver::{self, num};
use super::events;
use crate::tables::ClockRow;
use crate::two;
use crate::MarginParams;
use psibase::*;
use serde_json::{json, Value};

type R<T> = Result<T, String>;

const DAY: u32 = 86_400;

fn file(folder: &str, name: &str) -> Value {
    let path = format!("{}/{name}", driver::folder(folder));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The chain time a vector's second 0 is played at: a whole day (so a
/// whole sample, hour and day of the vector is one of the chain), after
/// everything the setup did.
fn day_after(b: &Bench) -> u32 {
    (b.now() / DAY + 1) * DAY
}

fn clock_row(b: &Bench, market: u32) -> R<ClockRow> {
    b.clock(market)
        .ok_or(format!("market {market} has no clock row"))
}

/// The `clockChanged` events among `events`, as (market, time).
fn clock_events(events: &[Value]) -> Vec<(u64, u64)> {
    events
        .iter()
        .filter(|e| e["name"] == "clockChanged")
        .map(|e| (num(&e["fields"][0]), num(&e["fields"][2])))
        .collect()
}

/// The first step of one of the two limit files: the market's creation.
fn clock_at_the_creation_of(name: &str) -> R<()> {
    let vector = file("vectors/tested", &format!("{name}.tvec.json"));
    let mut run = driver::setup(driver::fresh_chain(), &vector)?;
    let open = num(&vector["config"]["open"]) as u32;
    if let Some(why) = run.b.set_open(EX, open).refused {
        return Err(format!("setOpen({open}) is refused `{why}`"));
    }
    let day = day_after(&run.b);
    let step = &vector["steps"][0];
    let (action, tested) = (step["action"].as_str().unwrap(), &step["tested"]);
    if action != "createMarket" {
        return Err(format!("{name}: the first step is {action}"));
    }
    let time = day + num(&step["time"]) as u32;
    run.b.chain.start_block_at(BlockTime::from_ticks(time));
    let done = run.play(
        acct(step["sender"].as_str().unwrap()),
        action,
        &step["args"],
    );
    if let Some(why) = done.refused {
        return Err(format!("{name}: {action} is refused `{why}`"));
    }
    let (pool, c) = (run.b.pool(1), clock_row(&run.b, 1)?);
    let params = run.b.params(1).ok_or("no figures")?;
    let ours = [
        ("pool.base", pool.x.to_string()),
        ("pool.quote", pool.y.to_string()),
        ("clock.slow", c.slow.to_string()),
        ("clock.variance", c.variance.to_string()),
        ("clock.sample", c.sample.to_string()),
        ("clock.sum", c.sum.to_string()),
        (
            "clock.deviation",
            two::one_deviation(&c, &params).to_string(),
        ),
    ];
    for (figure, ours) in ours {
        let (of, member) = figure.split_once('.').unwrap();
        let stated = tested[of][member]
            .as_str()
            .ok_or(format!("{name}: the file states no {figure}"))?;
        if ours != stated {
            return Err(format!("{name}: {figure}: ours {ours}, tested {stated}"));
        }
    }
    if c.time != time {
        return Err(format!(
            "{name}: the clock's time is {}, not {time}",
            c.time
        ));
    }
    // The creation says its clock: one event 8, at its time.
    if clock_events(&done.more) != [(1, time as u64)] {
        return Err(format!("{name}: the creation said {:?}", done.more));
    }
    Ok(())
}

#[test]
fn the_clock_at_the_creation_of_tested_limit_buy_is_the_tested_models() {
    clock_at_the_creation_of("tested-limit-buy").unwrap_or_else(|why| panic!("{why}"));
}

#[test]
fn the_clock_at_the_creation_of_tested_limit_sell_is_the_tested_models() {
    clock_at_the_creation_of("tested-limit-sell").unwrap_or_else(|why| panic!("{why}"));
}

/// A MARKET MADE BETWEEN TWO WHOLE SAMPLES (`clock-first-sample`): event 8
/// of every step is the vector's, field for field, and one deviation at
/// the end is the vector's. Each step is a block at the vector's second.
#[test]
fn the_first_sample_of_a_market_made_between_two_samples() {
    let name = "clock-first-sample";
    let vector = file("vectors/stage2", &format!("{name}.vec.json"));
    let mut run = driver::setup(driver::fresh_chain(), &vector).unwrap();
    let open = num(&vector["config"]["open"]) as u32;
    assert_eq!(run.b.set_open(EX, open).refused, None);
    let day = day_after(&run.b);
    events::taken(&run.b.chain);
    for (i, step) in vector["steps"].as_array().unwrap().iter().enumerate() {
        let action = step["action"].as_str().unwrap();
        let sender = acct(step["sender"].as_str().unwrap());
        let time = day + num(&step["time"]) as u32;
        run.b.chain.start_block_at(BlockTime::from_ticks(time));
        let done = run.play(sender, action, &step["args"]);
        assert_eq!(done.refused, None, "step {i}");
        // The vector's event 8 of the step, and ours with the vector's time.
        let stated: Vec<Value> = step["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["name"] == "clockChanged")
            .map(|e| e["fields"].clone())
            .collect();
        assert!(!stated.is_empty(), "step {i}: the vector states no event 8");
        let ours: Vec<Value> = done
            .more
            .iter()
            .filter(|e| e["name"] == "clockChanged")
            .map(|e| {
                let mut fields = e["fields"].clone();
                fields[2] = json!(num(&fields[2]) - day as u64);
                fields
            })
            .collect();
        assert_eq!(ours, stated, "step {i} ({action}): event 8");
        // What the event says is what the row holds.
        let c = clock_row(&run.b, 1).unwrap();
        assert_eq!(
            json!([
                1,
                c.slow.to_string(),
                c.time - day,
                c.variance.to_string(),
                c.sample.to_string(),
                c.sum.to_string()
            ]),
            stated[0],
            "step {i}: the clock's row"
        );
    }
    let stated = vector["final"]["queries"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|q| q["answer"]["public"]["market"]["clock"]["deviation"].as_str())
        .expect("the vector's final deviation");
    let (c, params) = (clock_row(&run.b, 1).unwrap(), run.b.params(1).unwrap());
    assert_eq!(two::one_deviation(&c, &params).to_string(), stated);
}

/// A market of alice's, bob funded; and carol, who has nothing.
fn market(chain: Chain) -> (Bench, AccountNumber, AccountNumber, u32) {
    let (mut b, alice, bob, base, quote) = super::direct::world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    (b, alice, bob, market)
}

/// The figures a build starts with, as rule 21 declares them.
fn declared() -> MarginParams {
    MarginParams {
        speedPpm: MarginParams::defaults().speedPpm,
        slowWindow: 600,
        exitRatePpm: 50_000,
        exitDay: 86_400,
        exitGapCap: 600,
        exitGenerationsMax: 8,
        surchargeCapPpm: 30_000,
        deviationFloorPpm: 2_500,
        ..MarginParams::defaults()
    }
}

/// Rule 19: anybody may poke; a market that is not there is `no market`;
/// a second poke in the same block time moves nothing and says nothing.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn poke_is_anybodys_and_steps_once_a_block_time(chain: Chain) -> Result<(), Error> {
    let (mut b, _alice, _bob, market) = market(chain);
    let carol = b.account("carol");
    assert_eq!(
        b.poke(carol, market + 1).refused.as_deref(),
        Some("no market")
    );
    let made = b.clock(market).expect("a new market has its clock");
    let day = day_after(&b);
    b.held = true;
    events::taken(&b.chain);
    b.chain.start_block_at(BlockTime::from_ticks(day + 40));
    assert_eq!(b.poke(carol, market).refused, None);
    let first = b.clock(market).unwrap();
    assert_eq!(first.time, day + 40);
    assert_ne!(first, made);
    assert_eq!(b.poke(carol, market).refused, None);
    assert_eq!(b.clock(market).unwrap(), first, "a second step in one time");
    b.chain.start_block();
    assert_eq!(
        clock_events(&events::taken(&b.chain)),
        [(market as u64, (day + 40) as u64)]
    );
    Ok(())
}

/// THE ACTIONS THAT STEP A MARKET'S CLOCK, each the first of a later
/// block: a take, an entry, an entry in proportion, a placing, a pool
/// exit, `poke`. An order's cancel and claim do not (they trade nothing
/// with the pool and read no average).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn every_action_that_trades_or_enters_steps_the_clock(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, market) = market(chain);
    let m = b.market(market);
    let mut time = day_after(&b);
    let mut next = |b: &mut Bench| {
        time += 77;
        b.chain.start_block_at(BlockTime::from_ticks(time));
        time
    };
    let stepped = |b: &Bench, at: u32, what: &str| {
        assert_eq!(b.clock(market).unwrap().time, at, "{what}");
    };
    let at = next(&mut b);
    b.take(bob, market, 0, 0, 1_000_000, ratio(801, 8), 0).ok();
    stepped(&b, at, "take");
    let at = next(&mut b);
    b.enter_pool(bob, market, 1_000_000, 0, 0).ok();
    stepped(&b, at, "enterPool");
    let at = next(&mut b);
    b.enter_in_proportion(bob, market, m.base, 1_000_000, u64::MAX)
        .ok();
    stepped(&b, at, "enterInProportion");
    let at = next(&mut b);
    let order = b.post(bob, market, 1, 300_000, ratio(900, 8)).u64("order");
    stepped(&b, at, "placeLimit");
    let before = next(&mut b);
    b.claim(bob, order);
    b.cancel(bob, order).ok();
    stepped(&b, at, "claim and cancel");
    assert!(before > at);
    let at = next(&mut b);
    b.exit_pool(alice, market, 1_000, crate::Pair { base: 0, quote: 0 })
        .ok();
    stepped(&b, at, "exitPool");
    let at = next(&mut b);
    b.poke(bob, market).ok();
    stepped(&b, at, "poke");
    b.sound();
    Ok(())
}

/// Rule 20. Refused in this order: `not owner`, `not built`, `missing
/// part`. Accepted: the bits are the whole new value, and event 17 says
/// them and what the build has.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_open_refusals_in_their_order_and_its_event(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, _market) = market(chain);
    assert_eq!(b.config2(), None);
    // Not `ex`: before anything else, whatever the bits.
    for bits in [0, 2, 1 << 20] {
        assert_eq!(
            b.set_open(alice, bits).refused.as_deref(),
            Some("not owner"),
            "{bits}"
        );
    }
    // A part this build does not have, alone or beside one it has.
    for bits in [4, 8, 16, 2 | 64, 1 | 2 | 32, 1 << 31] {
        assert_eq!(
            b.set_open(EX, bits).refused.as_deref(),
            Some("not built"),
            "{bits}"
        );
    }
    assert_eq!(b.config2(), None, "a refused setOpen wrote");
    // Margin (1) needs the clock's part (2): alone it is `missing part`,
    // and nothing is written.
    assert_eq!(b.set_open(EX, 1).refused.as_deref(), Some("missing part"));
    assert_eq!(b.config2(), None, "a refused setOpen wrote");
    // Nothing open is a value too: the event says what is open (nothing)
    // and what this build has (the clock's part and margin, 2 and 1),
    // which are not the same.
    let done = b.set_open(EX, 0);
    assert_eq!(done.refused, None);
    assert_eq!(
        done.more,
        [json!({ "name": "openChanged", "fields": [0, 3] })]
    );
    let done = b.set_open(EX, 2);
    assert_eq!(done.refused, None);
    assert_eq!(
        done.more,
        [json!({ "name": "openChanged", "fields": [2, 3] })]
    );
    assert!(done.events.is_empty() && done.sent.is_empty());
    assert_eq!(b.config2().map(|c| c.open), Some(2));
    // The clock's part is never closed again; a part not built comes first.
    assert_eq!(b.set_open(EX, 0).refused.as_deref(), Some("missing part"));
    assert_eq!(b.set_open(EX, 4).refused.as_deref(), Some("not built"));
    // Margin in the clock's place closes the clock's part: `missing part`.
    assert_eq!(b.set_open(EX, 1).refused.as_deref(), Some("missing part"));
    assert_eq!(b.config2().map(|c| c.open), Some(2));
    // Setting what is set is accepted, and said.
    assert_eq!(b.set_open(EX, 2).more.len(), 1);
    // Margin beside the clock's part opens, and is never closed again.
    let done = b.set_open(EX, 3);
    assert_eq!(done.refused, None);
    assert_eq!(
        done.more,
        [json!({ "name": "openChanged", "fields": [3, 3] })]
    );
    assert_eq!(b.set_open(EX, 2).refused.as_deref(), Some("missing part"));
    assert_eq!(b.config2().map(|c| c.open), Some(3));
    Ok(())
}

/// Rule 21's refusals in their order, and each bound of `bad params` on
/// both of its sides.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_params_refusals_in_their_order(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, market) = market(chain);
    let good = declared();
    let bad = MarginParams {
        slowWindow: 0,
        ..good
    };
    assert_eq!(
        b.set_params(alice, market + 1, bad).refused.as_deref(),
        Some("not owner")
    );
    assert_eq!(
        b.set_params(alice, market, good).refused.as_deref(),
        Some("not owner")
    );
    assert_eq!(
        b.set_params(EX, market + 1, bad).refused.as_deref(),
        Some("no market")
    );
    let cases: [(&str, MarginParams, MarginParams); 6] = [
        (
            "slowWindow",
            bad,
            MarginParams {
                slowWindow: 1,
                ..good
            },
        ),
        (
            "exitDay",
            MarginParams { exitDay: 0, ..good },
            MarginParams { exitDay: 1, ..good },
        ),
        (
            "exitRatePpm",
            MarginParams {
                exitRatePpm: 1_000_001,
                ..good
            },
            MarginParams {
                exitRatePpm: 1_000_000,
                ..good
            },
        ),
        (
            "exitGenerationsMax, none",
            MarginParams {
                exitGenerationsMax: 0,
                ..good
            },
            MarginParams {
                exitGenerationsMax: 1,
                ..good
            },
        ),
        (
            "exitGenerationsMax, too many",
            MarginParams {
                exitGenerationsMax: 33,
                ..good
            },
            MarginParams {
                exitGenerationsMax: 32,
                ..good
            },
        ),
        (
            "surchargeCapPpm",
            MarginParams {
                surchargeCapPpm: 500_001,
                ..good
            },
            MarginParams {
                surchargeCapPpm: 500_000,
                ..good
            },
        ),
    ];
    for (what, refused, accepted) in cases {
        for to in [0, market] {
            assert_eq!(
                b.set_params(EX, to, refused).refused.as_deref(),
                Some("bad params"),
                "{what}, market {to}"
            );
            assert_eq!(
                b.set_params(EX, to, accepted).refused,
                None,
                "{what}, market {to}"
            );
        }
    }
    Ok(())
}

/// Rule 21, accepted. A new market takes the defaults as they stand; the
/// defaults set later do not reach a market that is there; event 16 says
/// the whole struct (market 0: the defaults).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_params_of_the_defaults_and_of_a_market(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, market) = market(chain);
    assert_eq!(b.params(market), Some(declared()));
    let wider = MarginParams {
        speedPpm: 77_000,
        slowWindow: 1_200,
        exitRatePpm: 40_000,
        exitDay: 43_200,
        exitGapCap: 300,
        exitGenerationsMax: 4,
        surchargeCapPpm: 20_000,
        deviationFloorPpm: 5_000,
        ..MarginParams::defaults()
    };
    let done = b.set_params(EX, 0, wider);
    assert_eq!(done.refused, None);
    assert_eq!(
        done.more,
        [json!({ "name": "paramsChanged", "fields": [0, events::params_json(&wider)] })]
    );
    assert_eq!(b.config2().map(|c| c.defaults), Some(wider));
    assert_eq!(b.params(market), Some(declared()), "a market that is there");
    // A market made now takes them.
    let (base, quote) = (b.token(4, true), b.token(4, true));
    b.fund(alice, base, 2_000_000_000);
    b.fund(alice, quote, 2_000_000_000);
    let second = b
        .create_market(alice, base, quote, 1_000_000_000, 1_000_000_000, 1000)
        .id() as u32;
    assert_eq!(b.params(second), Some(wider));
    Ok(())
}

/// Rule 21 for a market: THE CLOCK STEP RUNS FIRST, WITH THE OLD FIGURES,
/// then the new ones are kept. Event 16 comes before event 8. The average
/// after the action is the one the OLD window gives over the gap, and not
/// the one the new window gives (the two are told apart: the pool's price
/// was moved before, so the average is on its way).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_params_of_a_market_steps_its_clock_with_the_old_figures(chain: Chain) -> Result<(), Error> {
    let (mut b, _alice, bob, market) = market(chain);
    let day = day_after(&b);
    b.chain.start_block_at(BlockTime::from_ticks(day));
    b.take(bob, market, 0, 0, 20_000_000, ratio(900, 8), 0).ok();
    let (pool, before) = (b.pool(market), b.clock(market).unwrap());
    let old = b.params(market).unwrap();
    let new = MarginParams {
        slowWindow: 60,
        ..old
    };
    b.chain.start_block_at(BlockTime::from_ticks(day + 300));
    let done = b.set_params(EX, market, new);
    assert_eq!(done.refused, None);
    let after = b.clock(market).unwrap();
    let dt = after.time - before.time;
    assert_eq!(after.time, day + 300);
    let by = |window: u32| ex_model::clock::slow_after(before.slow, pool.x, pool.y, window, dt);
    assert_ne!(by(old.slowWindow), by(new.slowWindow));
    assert_eq!(after.slow, by(old.slowWindow), "the old window");
    assert_eq!(b.params(market), Some(new));
    let names: Vec<&str> = done
        .more
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["paramsChanged", "clockChanged"]);
    assert_eq!(
        done.more[0]["fields"],
        json!([market, events::params_json(&new)])
    );
    Ok(())
}

/// Rule 21, margin part 2: THE RATE'S PERIODS THAT HAVE PASSED ARE STEPPED
/// WITH THE OLD FIGURES TOO, then the new ones are kept. Nothing is owed,
/// so use is 0 and each whole period lowers the stored rate by the most
/// one step may: 50,000 millionths with the figures a market starts with,
/// 10,000 with the new ones. Five periods on, the two differ, and the row
/// holds the rate the model's `catch_up` gives with the OLD figures.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_params_of_a_market_steps_its_rate_with_the_old_figures(chain: Chain) -> Result<(), Error> {
    let (mut b, _alice, bob, market) = market(chain);
    let base = b.market(market).base;
    assert_eq!(b.set_open(EX, 3).refused, None);
    let day = day_after(&b);
    b.chain.start_block_at(BlockTime::from_ticks(day));
    // The first clock step with the part open makes the debt rows.
    assert_eq!(b.poke(bob, market).refused, None);
    let before = b.debt(market, base).expect("a debt row");
    let old = b.params(market).unwrap();
    assert_eq!((old.ratePeriod, old.rateMaxStepPpm), (3_600, 50_000));
    let new = MarginParams {
        rateMaxStepPpm: 10_000,
        ..old
    };
    let now = day + 5 * 3_600 + 7;
    b.chain.start_block_at(BlockTime::from_ticks(now));
    assert_eq!(b.set_params(EX, market, new).refused, None);
    let after = b.debt(market, base).expect("a debt row");
    let periods = ((now - before.rate_time) / 3_600) as u64;
    assert_eq!(periods, 5);
    let by = |p: &MarginParams| {
        ex_model::margin::catch_up(
            before.rate,
            0,
            periods,
            false,
            &p.model().pos,
            ex_model::Faults::NONE,
        )
    };
    assert_ne!(by(&old), by(&new));
    assert!(by(&old) < before.rate);
    assert_eq!(after.rate, by(&old), "the old figures");
    assert_eq!(after.rate_time, before.rate_time + 5 * 3_600);
    assert_eq!(b.params(market), Some(new));
    Ok(())
}
