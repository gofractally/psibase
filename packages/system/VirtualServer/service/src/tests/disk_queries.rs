//! WHAT A PAGE READS (gofractally/psibase#2445): the queries of
//! `INTERFACE.md`, against what the rows and the transactions say.

use super::disk::{buy, curve, disk_of, pool, pricing, put, remove, row, run, sell, setup, surge, ALICE, BOB};
use super::helpers::billing_events;
use crate::Wrapper;
use psibase::services::virtual_server::DISK_PRICE_BYTES;
use psibase::{Chain, MicroSeconds, ServiceWrapper};
use serde_json::Value;

fn gql(chain: &Chain, query: &str, token: &str) -> Value {
    let reply: Value = chain.graphql_auth(Wrapper::SERVICE, query, token).unwrap();
    assert!(reply["errors"].is_null(), "{query}: {}", reply["errors"]);
    reply["data"].clone()
}

fn refused(chain: &Chain, query: &str, token: &str) -> bool {
    let reply: Value = chain.graphql_auth(Wrapper::SERVICE, query, token).unwrap();
    !reply["errors"].is_null()
}

/// A decimal of the billing token (4 places) as its smallest unit.
fn units(value: &Value) -> i64 {
    let text = value.as_str().unwrap_or_else(|| panic!("not a decimal: {value}"));
    let negative = text.starts_with('-');
    let (whole, part) = text.trim_start_matches('-').split_once('.').unwrap_or((text, "0"));
    let n = whole.parse::<i64>().unwrap() * 10_000 + format!("{part:0<4}").parse::<i64>().unwrap();
    if negative { -n } else { n }
}

fn num(value: &Value) -> u64 {
    value.as_u64().or_else(|| value.as_str().and_then(|s| s.parse().ok())).unwrap_or_else(|| panic!("not a number: {value}"))
}

// THE STATE, AN ACCOUNT'S DISK, A QUOTE AND THE HISTORY.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_state_an_account_a_quote_and_the_history(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let alice = chain.login(ALICE, Wrapper::SERVICE)?;
    let bob = chain.login(BOB, Wrapper::SERVICE)?;
    let n = row(3000);

    // Alice: reserves 10000, stores a row (from the reservation), stores
    // a large one (beyond it), removes the first, gives 1000 back. Bob
    // removes her large row: to the pool; her next transaction redeems it.
    let reserved = run(&chain, vec![buy(ALICE, 10_000)]);
    run(&chain, vec![put(ALICE, 1, 3000)]);
    let big = run(&chain, vec![put(ALICE, 2, 20_000)]);
    run(&chain, vec![remove(ALICE, 1)]);
    let sold = run(&chain, vec![sell(ALICE, 1000)]);
    run(&chain, vec![remove(BOB, 2)]);

    // --- diskAccount, before the redemption
    let query = r#"query { diskAccount(account: "alice") { reserved paid accrued redeemable costBasis costBasisUnits costInUse costInUseUnits avgCost taken allowance surgePpm giveBackValue giveBackValueUnits } }"#;
    let account = gql(&chain, query, &alice)["diskAccount"].clone();
    let held = disk_of(&chain, ALICE);
    assert_eq!(num(&account["reserved"]), held.reserved);
    assert_eq!(num(&account["paid"]), row(20_000));
    assert_eq!(num(&account["accrued"]), row(20_000), "all of what bob removed accrues to her");
    assert_eq!(num(&account["redeemable"]), row(20_000));
    assert_eq!(num(&account["costBasisUnits"]), held.cost_basis);
    // What her disk in use cost: the large row, of which the first part
    // came from her reservation at its basis and the rest from the market.
    assert_eq!(num(&account["costInUseUnits"]), held.cost_in_use);
    assert_eq!(units(&account["costInUse"]) as u64, held.cost_in_use);
    assert!(held.cost_in_use > big.disk() as u64);
    assert_eq!(units(&account["costBasis"]) as u64, held.cost_basis);
    assert_eq!(units(&account["avgCost"]) as u64, (held.cost_basis as u128 * DISK_PRICE_BYTES as u128 / held.reserved as u128) as u64);
    assert_eq!(num(&account["allowance"]), 1024 * 1024 * 1024);
    assert_eq!(num(&account["surgePpm"]), 0);
    assert!(num(&account["giveBackValueUnits"]) > 0);
    // An account's disk is told to that account.
    assert!(refused(&chain, query, &bob));
    assert!(refused(&chain, query, ""));

    // --- diskState
    let state = gql(
        &chain,
        "query { diskState { capacity used reserved poolBytes paid unpaid left collateralUnits spotPrice spotPriceUnits surgeFeeUnits surgePpm index indexUnits indexWindowBlocks cumulative takenThisBlock avgTaken targetRate block } }",
        "",
    )["diskState"]
        .clone();
    let (p, s, the_pool) = (pricing(&chain), surge(&chain), pool(&chain));
    assert_eq!(num(&state["capacity"]), p.max_capacity);
    assert_eq!(num(&state["used"]), p.used());
    assert_eq!(num(&state["poolBytes"]), row(20_000));
    assert_eq!(num(&state["reserved"]), p.reserved - the_pool.bytes, "the accounts' alone");
    assert!(num(&state["reserved"]) >= held.reserved);
    assert_eq!(num(&state["paid"]), the_pool.sum_paid);
    assert_eq!(num(&state["left"]), p.remaining_capacity);
    assert_eq!(
        num(&state["capacity"]),
        num(&state["used"]) + num(&state["reserved"]) + num(&state["poolBytes"]) + num(&state["left"]),
        "used, reserved, pooled and left are all there is"
    );
    assert!(num(&state["unpaid"]) > 0 && num(&state["unpaid"]) <= num(&state["used"]));
    assert_eq!(num(&state["collateralUnits"]), p.collateral);
    assert_eq!(num(&state["spotPriceUnits"]), p.spot());
    assert_eq!(units(&state["spotPrice"]) as u64, p.spot());
    assert_eq!((num(&state["surgeFeeUnits"]), num(&state["surgePpm"])), (0, 0));
    assert_eq!(num(&state["indexWindowBlocks"]), 86_400);
    assert_eq!(num(&state["cumulative"]), s.cumulative);
    assert_eq!(num(&state["targetRate"]), 32_768);
    assert_eq!(num(&state["block"]), s.block as u64);
    assert!(num(&state["indexUnits"]) > 0);
    println!("diskState {state}");

    // --- diskQuote: for her (with her reservation and what she will
    // redeem), and for nobody in particular.
    let quote = |who: &str, bytes: u64, token: &str| {
        gql(
            &chain,
            &format!(
                "query {{ diskQuote(bytes: {bytes}{who}) {{ bytes reserve {{ bytes curveUnits networkSurgeUnits accountSurgeUnits totalUnits total }} useFromReservation use {{ bytes curveUnits totalUnits }} giveBackBytes giveBackUnits giveBackFeeUnits }} diskCost(bytes: {bytes}{who}) }}"
            ),
            token,
        )
    };
    let hers = quote(r#", account: "alice""#, 40_000, &alice);
    let q = &hers["diskQuote"];
    let cost = curve(&p).cost_of(40_000);
    assert_eq!(num(&q["reserve"]["curveUnits"]), cost);
    assert_eq!((num(&q["reserve"]["networkSurgeUnits"]), num(&q["reserve"]["accountSurgeUnits"])), (0, 0));
    assert_eq!(num(&q["reserve"]["totalUnits"]), cost);
    assert_eq!(units(&hers["diskCost"]) as u64, cost);
    // Storing 40000: her reservation and the redeemable bytes first.
    let covered = held.reserved + row(20_000);
    assert_eq!(num(&q["useFromReservation"]), covered);
    assert_eq!(num(&q["use"]["bytes"]), 40_000 - covered);
    assert_eq!(num(&q["use"]["totalUnits"]), curve(&p).cost_of(40_000 - covered));
    // Giving 40000 back: she has only her reservation to give.
    assert_eq!(num(&q["giveBackBytes"]), held.reserved);
    assert_eq!(num(&q["giveBackUnits"]), num(&account["giveBackValueUnits"]));
    // Nobody in particular: no reservation.
    let anyone = quote("", 40_000, "");
    assert_eq!(num(&anyone["diskQuote"]["useFromReservation"]), 0);
    assert_eq!(num(&anyone["diskQuote"]["use"]["totalUnits"]), cost);
    assert_eq!(num(&anyone["diskQuote"]["giveBackBytes"]), 0);
    // An account's quote is told to that account.
    assert!(refused(&chain, r#"query { diskQuote(bytes: 1, account: "alice") { bytes } }"#, &bob));
    // More than is left.
    assert!(refused(&chain, "query { diskQuote(bytes: 990000000000) { bytes } }", ""));

    // --- diskParams
    let params = gql(&chain, "query { diskParams { giveBackFeePpm surgeTargetRate surgeBlocksAvg surgeIdlePpm surgeCongestedPpm surgeDoublingSec surgeHalvingSec acctWindowBlocks acctAllowance acctFactorPpm indexWindowBlocks } }", "")["diskParams"].clone();
    assert_eq!((num(&params["giveBackFeePpm"]), num(&params["surgeTargetRate"])), (100_000, 32_768));

    // --- diskHistory: every movement, in order, each with its block and
    // its time. Her next transaction redeems what the pool accrued.
    let redeeming = run(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    let _ = redeeming;
    let history = gql(
        &chain,
        r#"query { diskHistory(account: "alice", first: 100) { pageInfo { hasNextPage hasPreviousPage } edges { cursor node { account kind bytes tokens tokensUnits curve netSurge acctSurge basisDelta reserved paid costBasis spotPrice block time } } } }"#,
        &alice,
    )["diskHistory"]
        .clone();
    let nodes: Vec<&Value> = history["edges"].as_array().unwrap().iter().map(|e| &e["node"]).collect();
    let kinds: Vec<&str> = nodes.iter().map(|n| n["kind"].as_str().unwrap()).collect();
    println!("HISTORY kinds {kinds:?}");
    assert_eq!(kinds, ["reserve", "useReserved", "useReserved", "useMarket", "free", "giveBack", "redeemed"]);
    for node in &nodes {
        assert_eq!(node["account"], "alice");
        assert!(num(&node["block"]) > 0, "{node}");
        // (The tester's clock starts at the epoch and steps a second a block.)
        assert!(num(&node["time"]) > 0 && num(&node["time"]) < 100_000, "{node}");
    }
    // (The two parts of one use are in one block.)
    assert!(nodes.windows(2).all(|w| num(&w[0]["block"]) <= num(&w[1]["block"]) && num(&w[0]["time"]) <= num(&w[1]["time"])));
    assert!(num(&nodes[0]["block"]) < num(&nodes[6]["block"]) && num(&nodes[0]["time"]) < num(&nodes[6]["time"]));
    // The reserve: bytes, what it cost, the reservation after.
    assert_eq!((num(&nodes[0]["bytes"]), num(&nodes[0]["reserved"])), (10_000, 10_000));
    assert_eq!(num(&nodes[0]["tokensUnits"]) as i64, reserved.disk());
    assert_eq!(units(&nodes[0]["tokens"]), reserved.disk());
    assert_eq!(units(&nodes[0]["curve"]), reserved.disk());
    assert_eq!(units(&nodes[0]["basisDelta"]), reserved.disk());
    // The use from the reservation: no tokens.
    assert_eq!((num(&nodes[1]["bytes"]), units(&nodes[1]["tokens"]), num(&nodes[1]["paid"])), (n, 0, n));
    assert!(units(&nodes[1]["basisDelta"]) < 0);
    // The large row: the rest of the reservation, then the market.
    assert_eq!(num(&nodes[2]["bytes"]) + num(&nodes[3]["bytes"]), row(20_000));
    assert_eq!(units(&nodes[3]["tokens"]), big.disk());
    assert_eq!(num(&nodes[3]["reserved"]), 0);
    // The free: the value it was given.
    assert_eq!((num(&nodes[4]["bytes"]), units(&nodes[4]["tokens"])), (n, 0));
    assert!(units(&nodes[4]["basisDelta"]) > 0);
    // The give-back: negative tokens.
    assert_eq!(units(&nodes[5]["tokens"]), sold.disk());
    assert!(sold.disk() < 0);
    // The redemption: the pooled bytes, reserved, off the bytes paid for.
    assert_eq!((num(&nodes[6]["bytes"]), num(&nodes[6]["paid"])), (row(20_000), 0));
    assert_eq!(num(&nodes[6]["reserved"]), n - 1000 + row(20_000));
    assert_eq!(history["pageInfo"]["hasNextPage"], false);
    // Pages: the last two, then the two before them.
    let page = |args: &str| {
        gql(&chain, &format!(r#"query {{ diskHistory(account: "alice", {args}) {{ pageInfo {{ hasNextPage hasPreviousPage }} edges {{ cursor node {{ kind }} }} }} }}"#), &alice)["diskHistory"].clone()
    };
    let last = page("last: 2");
    assert_eq!(last["edges"].as_array().unwrap().iter().map(|e| e["node"]["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["giveBack", "redeemed"]);
    assert_eq!(last["pageInfo"]["hasPreviousPage"], true);
    let before = page(&format!(r#"last: 2, before: "{}""#, last["edges"][0]["cursor"].as_str().unwrap()));
    assert_eq!(before["edges"].as_array().unwrap().iter().map(|e| e["node"]["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["useMarket", "free"]);
    let first = page("first: 3");
    assert_eq!(first["edges"].as_array().unwrap().len(), 3);
    assert_eq!(first["pageInfo"]["hasNextPage"], true);
    // Bob's: the bytes his transaction removed that were not his.
    let his = gql(&chain, r#"query { diskHistory(account: "bob", first: 10) { edges { node { kind bytes tokens } } } }"#, &bob)["diskHistory"].clone();
    assert_eq!(his["edges"][0]["node"]["kind"], "pooled");
    assert_eq!(num(&his["edges"][0]["node"]["bytes"]), row(20_000));
    // An account's history is told to that account.
    assert!(refused(&chain, r#"query { diskHistory(account: "alice", first: 1) { edges { cursor } } }"#, &bob));
    Ok(())
}

// THE PER-DAY FIGURES, from the summaries of every 10 blocks and the
// movements: nothing is kept per day.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_days(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let alice = chain.login(ALICE, Wrapper::SERVICE)?;
    let bob = chain.login(BOB, Wrapper::SERVICE)?;
    const DAY: i64 = 86_400_000_000;

    // Four days. On each: blocks, and alice reserves more, so that the
    // price is higher at each day's close than at its open.
    let mut closes = Vec::new();
    for day in 0..4u64 {
        if day > 0 {
            chain.start_block_after(MicroSeconds::from_ticks(DAY));
            chain.finish_block();
        }
        for _ in 0..12 {
            chain.start_block();
            chain.finish_block();
        }
        run(&chain, vec![buy(ALICE, 8_000 * (day + 1))]);
        if day == 1 {
            run(&chain, vec![put(ALICE, 1, 5000)]);
        }
        for _ in 0..25 {
            chain.start_block();
            chain.finish_block();
        }
        let held = disk_of(&chain, ALICE);
        // (All accounts' reserved bytes: setting up left the producer and
        // the issuer some.)
        let all = pricing(&chain).reserved - pool(&chain).bytes;
        closes.push((pricing(&chain).spot(), held.reserved, held.paid, held.cost_basis, all));
    }
    billing_events(&chain);

    let days = gql(
        &chain,
        "query { diskDays(days: 30) { day spotOpen spotHigh spotLow spotClose surgeOpen surgeHigh surgeLow surgeClose used reserved pool unpaid capacity index } }",
        "",
    )["diskDays"]
        .clone();
    let days = days.as_array().unwrap();
    println!("DAYS {}", serde_json::to_string(days).unwrap());
    assert_eq!(days.len(), 4, "one entry for each day that has a summary");
    for (i, day) in days.iter().enumerate() {
        assert_eq!(num(&day["day"]), num(&days[0]["day"]) + i as u64, "consecutive UTC days");
        let (open, high, low, close) = (units(&day["spotOpen"]), units(&day["spotHigh"]), units(&day["spotLow"]), units(&day["spotClose"]));
        assert!(low <= open && open <= high && low <= close && close <= high, "{day}");
        // (Day 0 opens before billing is set up, at the price of a budget
        // without bound.)
        assert!(i == 0 || close > open, "alice reserved during the day: {day}");
        // (The close is the last summary's price; the blocks after it
        // moved the curve by the few hundred bytes of the system's.)
        assert!((close as u64).abs_diff(closes[i].0) <= closes[i].0 / 100_000, "day {i}: {close} against {}", closes[i].0);
        assert_eq!((units(&day["surgeHigh"]), units(&day["surgeClose"])), (0, 0));
        assert_eq!(num(&day["reserved"]), closes[i].4);
        assert_eq!(num(&day["pool"]), 0);
        assert_eq!(num(&day["capacity"]), pricing(&chain).max_capacity);
        assert!(num(&day["used"]) > 0 && num(&day["unpaid"]) > 0 && units(&day["index"]) > 0);
        if i > 0 {
            // (To the system's few hundred bytes between the two summaries.)
            let last = units(&days[i - 1]["spotClose"]);
            assert!((open - last).abs() <= last / 100_000, "a day opens where the last closed: {open} after {last}");
        }
    }
    // The last two days only.
    let two = gql(&chain, "query { diskDays(days: 2) { day } }", "")["diskDays"].clone();
    assert_eq!(two.as_array().unwrap().len(), 2);
    assert_eq!(two[1]["day"], days[3]["day"]);

    // CPU and network prices by day, with the units they are prices of.
    let resources = gql(
        &chain,
        "query { resourceDays(days: 30) { cpuUnitNs netUnitBits days { day cpuOpen cpuHigh cpuLow cpuClose netOpen netHigh netLow netClose } } }",
        "",
    )["resourceDays"]
        .clone();
    println!("RESOURCE DAYS {resources}");
    assert_eq!((num(&resources["cpuUnitNs"]), num(&resources["netUnitBits"])), (1_000_000, 8));
    let rdays = resources["days"].as_array().unwrap();
    assert_eq!(rdays.len(), 4);
    for (day, disk_day) in rdays.iter().zip(days) {
        assert_eq!(day["day"], disk_day["day"]);
        for kind in ["cpu", "net"] {
            let at = |edge: &str| units(&day[format!("{kind}{edge}")]);
            assert!(at("Low") >= 1, "the price never falls under 1 unit: {day}");
            assert!(at("Low") <= at("Open") && at("Open") <= at("High") && at("Low") <= at("Close") && at("Close") <= at("High"));
        }
    }

    // The account's disk at each day's close.
    let query = r#"query { diskAccountDays(account: "alice", days: 30) { day reserved paid costBasis } }"#;
    let mine = gql(&chain, query, &alice)["diskAccountDays"].clone();
    println!("ACCOUNT DAYS {mine}");
    let mine = mine.as_array().unwrap();
    assert_eq!(mine.len(), 4);
    for (i, day) in mine.iter().enumerate() {
        assert_eq!(day["day"], days[i]["day"]);
        assert_eq!((num(&day["reserved"]), num(&day["paid"]), units(&day["costBasis"]) as u64), (closes[i].1, closes[i].2, closes[i].3), "day {i}");
    }
    assert!(refused(&chain, query, &bob), "an account's days are told to that account");
    // An account with no movement: the days, at nothing.
    let his = gql(&chain, r#"query { diskAccountDays(account: "bob", days: 30) { day reserved paid } }"#, &bob)["diskAccountDays"].clone();
    assert!(his.as_array().unwrap().iter().all(|d| num(&d["reserved"]) == 0 && num(&d["paid"]) == 0));

    // The summaries themselves.
    let summaries = gql(
        &chain,
        "query { blockUsageHistory(last: 3) { edges { node { blockNum timeSec netUsagePct cpuUsagePct diskUsagePct cpuPrice netPrice diskUsed diskReserved diskPool diskUnpaid diskCapacity spotPrice surgeFee surgePpm diskIndex } } } }",
        "",
    )["blockUsageHistory"]["edges"]
        .clone();
    let last = &summaries.as_array().unwrap().last().unwrap()["node"];
    println!("SUMMARY {last}");
    assert_eq!(num(&last["blockNum"]) % 10, 0);
    assert_eq!(num(&last["diskReserved"]), closes[3].4);
    assert_eq!(num(&last["diskCapacity"]), pricing(&chain).max_capacity);
    assert!((units(&last["spotPrice"]) as u64).abs_diff(closes[3].0) <= closes[3].0 / 100_000);
    assert!(units(&last["cpuPrice"]) >= 1 && units(&last["netPrice"]) >= 1);
    Ok(())
}

// WHAT THE PER-DAY QUERIES COST: timed over as many summaries as the test
// makes, for the figure per summary read. (A year is about 3.15 million.)
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn what_the_days_cost_to_read(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    const DAY: i64 = 86_400_000_000;
    let mut made = 0u32;
    for size in [50u32, 200, 800] {
        // `size` summaries more (10 blocks each), spread over days.
        for i in 0..size * 10 {
            if i % 2000 == 1999 {
                chain.start_block_after(MicroSeconds::from_ticks(DAY));
            } else {
                chain.start_block();
            }
            chain.finish_block();
        }
        made += size;
        let timed = |query: &str| {
            let started = std::time::Instant::now();
            let data = gql(&chain, query, "");
            (started.elapsed().as_micros() as u64, data)
        };
        let (disk_us, days) = timed("query { diskDays(days: 366) { day spotOpen spotHigh spotLow spotClose surgeHigh used reserved pool } }");
        let (res_us, _) = timed("query { resourceDays(days: 366) { days { day cpuOpen cpuHigh cpuLow cpuClose netOpen netHigh netLow netClose } } }");
        let (state_us, _) = timed("query { diskState { used } }");
        println!(
            "DAYS COST with about {made} summaries on the chain ({} days): diskDays {disk_us} us, resourceDays {res_us} us (diskState, which reads no event: {state_us} us): about {} us a summary",
            days["diskDays"].as_array().unwrap().len(),
            disk_us.saturating_sub(state_us) / made as u64
        );
    }
    Ok(())
}
