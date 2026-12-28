//! WHAT A PAGE READS (gofractally/psibase#2445): the queries of
//! `INTERFACE.md`, against what the rows and the transactions say.

use super::disk::{
    buy, curve, disk_of, pool, pricing, put, remove, row, run, sell, setup, surge, transacts,
    ALICE, BOB,
};
use super::helpers::billing_events;
use crate::Wrapper;
use psibase::services::virtual_server::{
    Summary, BILLING_HISTORY, CANDLE_INTERVALS, DISK_PRICE_BYTES,
};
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
    let text = value
        .as_str()
        .unwrap_or_else(|| panic!("not a decimal: {value}"));
    let negative = text.starts_with('-');
    let (whole, part) = text
        .trim_start_matches('-')
        .split_once('.')
        .unwrap_or((text, "0"));
    let n = whole.parse::<i64>().unwrap() * 10_000 + format!("{part:0<4}").parse::<i64>().unwrap();
    if negative {
        -n
    } else {
        n
    }
}

fn num(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

// THE STATE, AN ACCOUNT'S DISK, A QUOTE AND THE HISTORY.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_state_an_account_a_quote_and_the_history(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let alice = chain.login(ALICE, Wrapper::SERVICE)?;
    let bob = chain.login(BOB, Wrapper::SERVICE)?;
    let n = row(3000);
    // Alice has her billing kept in the history: what each transaction
    // did to her disk is then kept with it. Bob does not.
    run(
        &chain,
        vec![Wrapper::pack_from(ALICE).set_billing_events(BILLING_HISTORY)],
    );

    // Alice: reserves 10000, stores a row (from the reservation), stores
    // a large one (beyond it), removes the first, gives 1000 back. Bob
    // removes her large row: to the pool; her next transaction redeems it.
    let reserved = run(&chain, vec![buy(ALICE, 10_000)]);
    run(&chain, vec![put(ALICE, 1, 3000)]);
    let big = run(&chain, vec![put(ALICE, 2, 20_000)]);
    run(&chain, vec![remove(ALICE, 1)]);
    let sold = run(&chain, vec![sell(ALICE, 1000)]);
    let removed = run(&chain, vec![remove(BOB, 2)]);
    // (Bob is told, in the one event of his transaction, that the bytes
    // went to the pool; nothing is kept for him.)
    assert_eq!(
        (removed.billed.disk_pooled, removed.billed.disk_freed),
        (row(20_000), 0)
    );

    // --- diskAccount, before the redemption
    let query = r#"query { diskAccount(account: "alice") { reserved paid accrued redeemable costBasis costBasisUnits costInUse costInUseUnits avgCost taken allowance surgePpm giveBackValue giveBackValueUnits } }"#;
    let account = gql(&chain, query, &alice)["diskAccount"].clone();
    let held = disk_of(&chain, ALICE);
    assert_eq!(num(&account["reserved"]), held.reserved);
    assert_eq!(num(&account["paid"]), row(20_000));
    assert_eq!(
        num(&account["accrued"]),
        row(20_000),
        "all of what bob removed accrues to her"
    );
    assert_eq!(num(&account["redeemable"]), row(20_000));
    assert_eq!(num(&account["costBasisUnits"]), held.cost_basis);
    // What her disk in use cost: the large row, of which the first part
    // came from her reservation at its basis and the rest from the market.
    assert_eq!(num(&account["costInUseUnits"]), held.cost_in_use);
    assert_eq!(units(&account["costInUse"]) as u64, held.cost_in_use);
    assert!(held.cost_in_use > big.disk() as u64);
    assert_eq!(units(&account["costBasis"]) as u64, held.cost_basis);
    assert_eq!(
        units(&account["avgCost"]) as u64,
        (held.cost_basis as u128 * DISK_PRICE_BYTES as u128 / held.reserved as u128) as u64
    );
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
    assert_eq!(
        num(&state["reserved"]),
        p.reserved - the_pool.bytes,
        "the accounts' alone"
    );
    assert!(num(&state["reserved"]) >= held.reserved);
    assert_eq!(num(&state["paid"]), the_pool.sum_paid);
    assert_eq!(num(&state["left"]), p.remaining_capacity);
    assert_eq!(
        num(&state["capacity"]),
        num(&state["used"])
            + num(&state["reserved"])
            + num(&state["poolBytes"])
            + num(&state["left"]),
        "used, reserved, pooled and left are all there is"
    );
    assert!(num(&state["unpaid"]) > 0 && num(&state["unpaid"]) <= num(&state["used"]));
    assert_eq!(num(&state["collateralUnits"]), p.collateral);
    assert_eq!(num(&state["spotPriceUnits"]), p.spot());
    assert_eq!(units(&state["spotPrice"]) as u64, p.spot());
    assert_eq!(
        (num(&state["surgeFeeUnits"]), num(&state["surgePpm"])),
        (0, 0)
    );
    assert_eq!(num(&state["indexWindowBlocks"]), 86_400);
    // THE STATE IS OF THE BLOCK THE QUERY IS ANSWERED IN, the one after
    // the last block made (gofractally/psibase#3478): the figures of the
    // row, which is of the last block made (bob's transaction was in it),
    // brought up by one block. The sum has taken the spot price in once
    // more, and nothing has been taken from the market in that block.
    assert_eq!(num(&state["block"]), s.block as u64 + 1);
    assert_eq!(
        num(&state["cumulative"]),
        s.cumulative.wrapping_add(p.spot())
    );
    let taken = &state["takenThisBlock"];
    assert_eq!(
        taken
            .as_i64()
            .or_else(|| taken.as_str().and_then(|text| text.parse().ok())),
        Some(0),
        "{state}"
    );
    assert_eq!(num(&state["targetRate"]), 32_768);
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
    assert_eq!(
        (
            num(&q["reserve"]["networkSurgeUnits"]),
            num(&q["reserve"]["accountSurgeUnits"])
        ),
        (0, 0)
    );
    assert_eq!(num(&q["reserve"]["totalUnits"]), cost);
    assert_eq!(units(&hers["diskCost"]) as u64, cost);
    // Storing 40000: her reservation and the redeemable bytes first.
    let covered = held.reserved + row(20_000);
    assert_eq!(num(&q["useFromReservation"]), covered);
    assert_eq!(num(&q["use"]["bytes"]), 40_000 - covered);
    assert_eq!(
        num(&q["use"]["totalUnits"]),
        curve(&p).cost_of(40_000 - covered)
    );
    // Giving 40000 back: she has only her reservation to give.
    assert_eq!(num(&q["giveBackBytes"]), held.reserved);
    assert_eq!(
        num(&q["giveBackUnits"]),
        num(&account["giveBackValueUnits"])
    );
    // Nobody in particular: no reservation.
    let anyone = quote("", 40_000, "");
    assert_eq!(num(&anyone["diskQuote"]["useFromReservation"]), 0);
    assert_eq!(num(&anyone["diskQuote"]["use"]["totalUnits"]), cost);
    assert_eq!(num(&anyone["diskQuote"]["giveBackBytes"]), 0);
    // An account's quote is told to that account.
    assert!(refused(
        &chain,
        r#"query { diskQuote(bytes: 1, account: "alice") { bytes } }"#,
        &bob
    ));
    // More than is left.
    assert!(refused(
        &chain,
        "query { diskQuote(bytes: 990000000000) { bytes } }",
        ""
    ));

    // --- diskParams
    let params = gql(&chain, "query { diskParams { giveBackFeePpm surgeTargetRate surgeBlocksAvg surgeIdlePpm surgeCongestedPpm surgeDoublingSec surgeHalvingSec acctWindowBlocks acctAllowance acctFactorPpm indexWindowBlocks } }", "")["diskParams"].clone();
    assert_eq!(
        (
            num(&params["giveBackFeePpm"]),
            num(&params["surgeTargetRate"])
        ),
        (100_000, 32_768)
    );

    // --- diskHistory: what each of her transactions did to her disk, in
    // order, each with its block and its time and her disk after it: the
    // records of her billing that are kept because she asked. Her next
    // transaction redeems what the pool accrued.
    run(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    let fields = "account block time diskAdded diskRemoved diskFromReserve diskFromMarket diskBought diskSold diskFreed diskPooled diskRedeemed diskCurve diskCurveUnits diskSurgeUnits diskCost diskCostUnits reserved paid costBasis costBasisUnits costInUseUnits";
    let history = gql(
        &chain,
        &format!(r#"query {{ diskHistory(account: "alice", first: 100) {{ pageInfo {{ hasNextPage hasPreviousPage }} edges {{ cursor node {{ {fields} }} }} }} }}"#),
        &alice,
    )["diskHistory"]
        .clone();
    let nodes: Vec<&Value> = history["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["node"])
        .collect();
    println!("HISTORY {}", serde_json::to_string(&nodes).unwrap());
    assert_eq!(
        nodes.len(),
        6,
        "one record for each transaction that moved her disk"
    );
    for node in &nodes {
        assert_eq!(node["account"], "alice");
        assert!(num(&node["block"]) > 0, "{node}");
        // (The tester's clock starts at the epoch and steps a second a block.)
        assert!(
            num(&node["time"]) > 0 && num(&node["time"]) < 100_000,
            "{node}"
        );
    }
    assert!(nodes
        .windows(2)
        .all(|w| num(&w[0]["block"]) < num(&w[1]["block"])
            && num(&w[0]["time"]) < num(&w[1]["time"])));
    let signed = |v: &Value| v.as_str().unwrap().parse::<i64>().unwrap();
    // The reserve: bytes, what it cost, the reservation after.
    assert_eq!(
        (
            num(&nodes[0]["diskBought"]),
            num(&nodes[0]["reserved"]),
            num(&nodes[0]["paid"])
        ),
        (10_000, 10_000, 0)
    );
    assert_eq!(signed(&nodes[0]["diskCostUnits"]), reserved.disk());
    assert_eq!(units(&nodes[0]["diskCost"]), reserved.disk());
    assert_eq!(num(&nodes[0]["diskCurveUnits"]) as i64, reserved.disk());
    assert_eq!(units(&nodes[0]["diskCurve"]), reserved.disk());
    assert_eq!(num(&nodes[0]["costBasisUnits"]) as i64, reserved.disk());
    assert_eq!(units(&nodes[0]["costBasis"]), reserved.disk());
    // The use from the reservation: no tokens.
    assert_eq!(
        (
            num(&nodes[1]["diskFromReserve"]),
            num(&nodes[1]["diskFromMarket"]),
            signed(&nodes[1]["diskCostUnits"]),
            num(&nodes[1]["paid"])
        ),
        (n, 0, 0, n)
    );
    assert_eq!(num(&nodes[1]["reserved"]), 10_000 - n);
    assert!(num(&nodes[1]["costInUseUnits"]) > 0);
    // The large row: the rest of the reservation, then the market.
    assert_eq!(num(&nodes[2]["diskFromReserve"]), 10_000 - n);
    assert_eq!(
        num(&nodes[2]["diskFromReserve"]) + num(&nodes[2]["diskFromMarket"]),
        row(20_000)
    );
    assert_eq!(signed(&nodes[2]["diskCostUnits"]), big.disk());
    assert_eq!(
        (num(&nodes[2]["diskCurveUnits"]) + num(&nodes[2]["diskSurgeUnits"])) as i64,
        big.disk()
    );
    assert_eq!(
        (num(&nodes[2]["reserved"]), num(&nodes[2]["paid"])),
        (0, n + row(20_000))
    );
    // The free: no tokens; the bytes are her reserved bytes again.
    assert_eq!(
        (
            num(&nodes[3]["diskFreed"]),
            signed(&nodes[3]["diskCostUnits"]),
            num(&nodes[3]["reserved"])
        ),
        (n, 0, n)
    );
    assert!(num(&nodes[3]["costBasisUnits"]) > 0);
    // The give-back: she is paid.
    assert_eq!(num(&nodes[4]["diskSold"]), 1000);
    assert_eq!(signed(&nodes[4]["diskCostUnits"]), sold.disk());
    assert!(sold.disk() < 0);
    // The redemption: the pooled bytes, reserved, off the bytes paid for.
    assert_eq!(
        (num(&nodes[5]["diskRedeemed"]), num(&nodes[5]["paid"])),
        (row(20_000), 0)
    );
    assert_eq!(num(&nodes[5]["reserved"]), n - 1000 + row(20_000));
    assert_eq!(history["pageInfo"]["hasNextPage"], false);
    // Pages: the last two, then the two before them.
    let page = |args: &str| {
        gql(&chain, &format!(r#"query {{ diskHistory(account: "alice", {args}) {{ pageInfo {{ hasNextPage hasPreviousPage }} edges {{ cursor node {{ diskSold diskRedeemed diskFreed diskFromMarket }} }} }} }}"#), &alice)["diskHistory"].clone()
    };
    let last = page("last: 2");
    let of = |page: &Value, field: &str| {
        page["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| num(&e["node"][field]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (of(&last, "diskSold"), of(&last, "diskRedeemed")),
        (vec![1000, 0], vec![0, row(20_000)])
    );
    assert_eq!(last["pageInfo"]["hasPreviousPage"], true);
    let before = page(&format!(
        r#"last: 2, before: "{}""#,
        last["edges"][0]["cursor"].as_str().unwrap()
    ));
    assert_eq!(
        (
            of(&before, "diskFromMarket")[0] > 0,
            of(&before, "diskFreed")
        ),
        (true, vec![0, n])
    );
    let first = page("first: 3");
    assert_eq!(first["edges"].as_array().unwrap().len(), 3);
    assert_eq!(first["pageInfo"]["hasNextPage"], true);
    // Bob has not asked for his billing to be kept: nothing is.
    let his = gql(
        &chain,
        r#"query { diskHistory(account: "bob", first: 10) { edges { node { diskPooled } } } }"#,
        &bob,
    )["diskHistory"]
        .clone();
    assert_eq!(his["edges"].as_array().unwrap().len(), 0);
    // An account's history is told to that account.
    assert!(refused(
        &chain,
        r#"query { diskHistory(account: "alice", first: 1) { edges { cursor } } }"#,
        &bob
    ));
    Ok(())
}

const HOUR: i64 = 3_600_000_000;
const BAR: &str = "time interval complete spotOpen spotHigh spotLow spotClose surgeOpen surgeHigh surgeLow surgeClose cpuOpen cpuHigh cpuLow cpuClose netOpen netHigh netLow netClose used reserved pool unpaid capacity index";

fn bars(chain: &Chain, args: &str) -> Value {
    gql(chain, &format!("query {{ candles({args}) {{ pageInfo {{ hasNextPage }} edges {{ cursor node {{ {BAR} }} }} }} }}"), "")["candles"].clone()
}

// THE BARS: the open bar of each
// resolution is a row, brought up to date in every block that has a
// billed transaction, by the first of them (gofractally/psibase#3478: no
// block's start is reported to the service); a bar that has closed is a
// history event. A read is the open bar and the newest closed ones, at
// most 100. A BLOCK WITH NO BILLED TRANSACTION LEAVES NO FIGURE IN A BAR,
// and a bucket of time with no such block has no bar: so somebody
// transacts in every hour here.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_bars(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    chain.start_block();
    chain.finish_block();
    // Before any bar has closed: the open one of each resolution.
    for interval in CANDLE_INTERVALS {
        let page = bars(&chain, &format!("interval: {interval}"));
        let edges = page["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 1, "{interval}: {page}");
        assert_eq!(
            (edges[0]["cursor"].as_str(), &edges[0]["node"]["complete"]),
            (Some("open"), &Value::Bool(false))
        );
        assert_eq!(num(&edges[0]["node"]["interval"]), interval as u64);
        assert_eq!(page["pageInfo"]["hasNextPage"], false);
    }
    // 40 hours, a few blocks in each, and alice reserves more every third
    // hour, so that the price rises; in the other hours bob transacts.
    for hour in 0..40u64 {
        chain.start_block_after(MicroSeconds::from_ticks(HOUR));
        chain.finish_block();
        if hour % 3 == 0 {
            run(&chain, vec![buy(ALICE, 8_000 * (hour + 1))]);
        } else {
            transacts(&chain, BOB);
        }
        for _ in 0..3 {
            chain.start_block();
            chain.finish_block();
        }
    }
    billing_events(&chain);
    chain.start_block();
    chain.finish_block();
    let (p, the_pool) = (pricing(&chain), pool(&chain));

    let page = bars(&chain, "interval: 7200");
    let edges = page["edges"].as_array().unwrap();
    println!(
        "BARS 2h {}",
        serde_json::to_string(&edges[..3.min(edges.len())]).unwrap()
    );
    assert!(
        edges.len() >= 20 && edges.len() <= 22,
        "{} bars of two hours in 40 hours",
        edges.len()
    );
    assert_eq!(page["pageInfo"]["hasNextPage"], false);
    assert_eq!(
        (edges[0]["cursor"].as_str(), &edges[0]["node"]["complete"]),
        (Some("open"), &Value::Bool(false))
    );
    // The open bar says what is now.
    let open = &edges[0]["node"];
    assert_eq!(units(&open["spotClose"]) as u64, p.spot());
    assert_eq!(
        (
            num(&open["used"]),
            num(&open["reserved"]),
            num(&open["pool"]),
            num(&open["capacity"])
        ),
        (
            p.used(),
            p.reserved - the_pool.bytes,
            the_pool.bytes,
            p.max_capacity
        )
    );
    assert!(num(&open["unpaid"]) > 0 && units(&open["index"]) > 0);
    for (i, edge) in edges.iter().enumerate() {
        let bar = &edge["node"];
        assert_eq!(num(&bar["time"]) % 7200, 0);
        assert_eq!(bar["complete"], Value::Bool(i > 0), "{bar}");
        for kind in ["spot", "surge", "cpu", "net"] {
            let at = |edge: &str| units(&bar[format!("{kind}{edge}")]);
            assert!(
                at("Low") <= at("Open")
                    && at("Open") <= at("High")
                    && at("Low") <= at("Close")
                    && at("Close") <= at("High"),
                "{kind}: {bar}"
            );
        }
        assert!(
            units(&bar["cpuLow"]) >= 1 && units(&bar["netLow"]) >= 1,
            "a price never falls under 1 unit: {bar}"
        );
        assert_eq!(units(&bar["surgeHigh"]), 0);
        if i > 0 {
            // Newest first, a bar after a bar: the newer opens where the
            // older closed (to the system's few hundred bytes).
            let newer = &edges[i - 1]["node"];
            assert_eq!(
                num(&newer["time"]),
                num(&bar["time"]) + 7200,
                "consecutive buckets"
            );
            let (opened, closed) = (units(&newer["spotOpen"]), units(&bar["spotClose"]));
            assert!(
                (opened - closed).abs() <= closed / 100_000,
                "{opened} after {closed}"
            );
            assert!(edge["cursor"].as_str().unwrap().parse::<u64>().is_ok());
        }
    }
    // Alice reserved during the 40 hours: the price rose. (No bar spans
    // the setting up of billing, before which the price is of a budget
    // without bound: the bars start again there.)
    let oldest = &edges.last().unwrap()["node"];
    assert!(units(&edges[0]["node"]["spotClose"]) > units(&oldest["spotOpen"]));
    assert!(
        units(&oldest["spotHigh"]) < 2 * units(&edges[0]["node"]["spotClose"]),
        "{oldest}"
    );
    // Pages, newest first: three, and the three after them.
    let first = bars(&chain, "interval: 7200, first: 3");
    let first_edges = first["edges"].as_array().unwrap();
    assert_eq!(
        (first_edges.len(), &first["pageInfo"]["hasNextPage"]),
        (3, &Value::Bool(true))
    );
    let next = bars(
        &chain,
        &format!(
            r#"interval: 7200, first: 3, after: "{}""#,
            first_edges[2]["cursor"].as_str().unwrap()
        ),
    );
    let next_edges = next["edges"].as_array().unwrap();
    assert_eq!(next_edges.len(), 3);
    assert_eq!(next_edges[0]["node"]["time"], edges[3]["node"]["time"]);
    assert_eq!(next_edges[2]["node"], edges[5]["node"]);
    // After the open bar: the closed ones.
    let closed = bars(&chain, r#"interval: 7200, first: 2, after: "open""#);
    assert_eq!(closed["edges"][0]["node"], edges[1]["node"]);
    // The coarser resolutions: five or six bars of 8 hours, two of a day,
    // one of four days.
    let eight = bars(&chain, "interval: 28800");
    assert!(
        (5..=7).contains(&eight["edges"].as_array().unwrap().len()),
        "{eight}"
    );
    let day = bars(&chain, "interval: 86400");
    assert!(
        (2..=3).contains(&day["edges"].as_array().unwrap().len()),
        "{day}"
    );
    // A day's bar spans its two-hour bars: its high is their highest.
    let closed_day = &day["edges"][1]["node"];
    let within: Vec<&Value> = edges
        .iter()
        .map(|e| &e["node"])
        .filter(|b| num(&b["time"]) / 86_400 == num(&closed_day["time"]) / 86_400)
        .collect();
    assert_eq!(
        units(&closed_day["spotHigh"]),
        within.iter().map(|b| units(&b["spotHigh"])).max().unwrap()
    );
    assert_eq!(
        units(&closed_day["spotLow"]),
        within.iter().map(|b| units(&b["spotLow"])).min().unwrap()
    );
    assert!(!bars(&chain, "interval: 345600")["edges"]
        .as_array()
        .unwrap()
        .is_empty());
    // No other resolution.
    assert!(refused(
        &chain,
        "query { candles(interval: 3600) { edges { cursor } } }",
        ""
    ));

    // ONCE A BLOCK, TO EVERYBODY: a UI event with the figures of the
    // block's start. It is stored nowhere.
    chain.start_block();
    let summaries = billing_events(&chain).summaries;
    if !crate::events::EMIT_BLOCK_SUMMARY {
        // (Not emitted yet: see the constant.)
        assert!(summaries.is_empty());
        return Ok(());
    }
    let told: &Summary = summaries.last().expect("a summary a block");
    let (p, the_pool) = (pricing(&chain), pool(&chain));
    assert_eq!(told.spot_price, p.spot());
    assert_eq!((told.surge_fee, told.surge_ppm), (0, 0));
    assert_eq!(
        (
            told.disk_used,
            told.disk_reserved,
            told.disk_pool,
            told.disk_capacity
        ),
        (
            p.used(),
            p.reserved - the_pool.bytes,
            the_pool.bytes,
            p.max_capacity
        )
    );
    assert!(
        told.block_num > 0
            && told.time_sec > 0
            && told.cpu_price >= 1
            && told.net_price >= 1
            && told.disk_index > 0
    );
    println!("SUMMARY {told:?}: {} bytes of data", Summary::SIZE);
    Ok(())
}

// A BAR WHOSE TIME HAS ENDED IS SHOWN CLOSED, BEFORE ANYTHING HAS WRITTEN
// IT SO (gofractally/psibase#3478). A bar closes, in the rows, when the
// first billed transaction after its time brings the figures up: it is
// then a history event. Between the bar's end and that transaction a
// page is told the same: the bar closed, under the cursor `closing`,
// after the bar that is open now, with the figures the transaction then
// stores.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_bar_whose_time_has_ended_is_shown_closed_before_it_is_written(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    // A billed transaction: its block's figures are in the open bars.
    run(&chain, vec![buy(ALICE, 8_000)]);
    let page = bars(&chain, "interval: 7200");
    let edges = page["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1, "{page}");
    assert_eq!(
        (edges[0]["cursor"].as_str(), &edges[0]["node"]["complete"]),
        (Some("open"), &Value::Bool(false))
    );
    let bucket = num(&edges[0]["node"]["time"]);

    // Three hours with no transaction: the bar's two hours have ended, and
    // nothing has been written since.
    chain.start_block_after(MicroSeconds::from_ticks(3 * HOUR));
    chain.finish_block();
    let page = bars(&chain, "interval: 7200");
    let edges = page["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "{page}");
    assert_eq!(page["pageInfo"]["hasNextPage"], false);
    // The bar that is open now, of a later bucket...
    assert_eq!(
        (edges[0]["cursor"].as_str(), &edges[0]["node"]["complete"]),
        (Some("open"), &Value::Bool(false))
    );
    assert!(num(&edges[0]["node"]["time"]) > bucket, "{page}");
    // ...and the one that was open, closed.
    let closing = edges[1]["node"].clone();
    assert_eq!(
        (edges[1]["cursor"].as_str(), &closing["complete"]),
        (Some("closing"), &Value::Bool(true)),
        "a bar is not shown open after its time has ended"
    );
    assert_eq!(num(&closing["time"]), bucket);
    // The pages around it: after the open bar comes this one, and after
    // this one the history, which has no bar yet.
    let after_open = bars(&chain, r#"interval: 7200, first: 5, after: "open""#);
    assert_eq!(after_open["edges"].as_array().unwrap().len(), 1);
    assert_eq!(after_open["edges"][0]["cursor"], "closing");
    assert_eq!(after_open["edges"][0]["node"], closing);
    let after_closing = bars(&chain, r#"interval: 7200, first: 5, after: "closing""#);
    assert!(
        after_closing["edges"].as_array().unwrap().is_empty(),
        "{after_closing}"
    );
    let only_open = bars(&chain, "interval: 7200, first: 1");
    assert_eq!(only_open["edges"].as_array().unwrap().len(), 1);
    assert_eq!(only_open["pageInfo"]["hasNextPage"], true);

    // The next billed transaction writes it: the same bar, with the same
    // figures, in the history.
    transacts(&chain, BOB);
    let page = bars(&chain, "interval: 7200");
    let edges = page["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "{page}");
    assert_eq!(edges[0]["cursor"], "open");
    assert!(
        edges[1]["cursor"].as_str().unwrap().parse::<u64>().is_ok(),
        "{page}"
    );
    assert_eq!(
        edges[1]["node"], closing,
        "the figures a page was told are the figures stored"
    );
    Ok(())
}

// WHAT A PAGE OF BARS COSTS TO READ: 100 bars of each resolution, with
// more than that in the history (400 days, a block every two hours, a
// billed transaction in each: a block without one leaves no bar).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn what_a_page_of_bars_costs_to_read(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let days = if std::env::var("VSERVER_MEASURE").is_ok() {
        404
    } else {
        12
    };
    for _ in 0..days * 12 {
        chain.start_block_after(MicroSeconds::from_ticks(2 * HOUR));
        let trace =
            super::helpers::push_actions(&chain, vec![Wrapper::pack_from(BOB).conf_buffer(None)]);
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
        chain.finish_block();
    }
    chain.start_block();
    chain.finish_block();
    let timed = |query: &str| {
        let started = std::time::Instant::now();
        let data = gql(&chain, query, "");
        (started.elapsed().as_micros() as u64, data)
    };
    let (state_us, _) = timed("query { diskState { used } }");
    for interval in CANDLE_INTERVALS {
        let query = format!("query {{ candles(interval: {interval}, first: 100) {{ pageInfo {{ hasNextPage }} edges {{ cursor node {{ {BAR} }} }} }} }}");
        let (first_us, data) = timed(&query);
        let again: Vec<u64> = (0..5).map(|_| timed(&query).0).collect();
        let edges = data["candles"]["edges"].as_array().unwrap();
        println!(
            "BARS COST interval {interval}: {} bars read in {first_us} us, then {again:?} us (a query that reads no event: {state_us} us); more in the history: {}",
            edges.len(),
            data["candles"]["pageInfo"]["hasNextPage"]
        );
        let closed_bars = days as u64 * 86_400 / interval as u64;
        assert_eq!(edges.len() as u64, (closed_bars + 1).min(100), "{interval}");
    }
    Ok(())
}

// A TRANSACTION THAT WRITES AS MUCH AS IT REMOVES HAS A ROW IN THE HISTORY
// (seen by hand: the first account of a fresh chain unpinned a one-row
// file; the unpin wrote the empty folder's rows again, as many bytes as it
// removed, and the history had no row for it). Nothing moves between her
// reserved disk, the market and the pool, and the record still says the
// bytes written and removed. An account that has not asked for its history
// gets no history event for it.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_transaction_that_writes_as_much_as_it_removes_has_a_row(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    let alice = chain.login(ALICE, Wrapper::SERVICE)?;
    let swap = |who, from: u8, to: u8| t_storage::Wrapper::pack_from(who).swap(from, to, 20, 1000);
    run(
        &chain,
        vec![Wrapper::pack_from(ALICE).set_billing_events(BILLING_HISTORY)],
    );
    run(&chain, vec![put(ALICE, 1, 1000)]);
    let before = disk_of(&chain, ALICE);
    billing_events(&chain);
    let swapped = run(&chain, vec![swap(ALICE, 1, 2)]);
    // Applied, and settled for what it wrote and removed; her disk is as it was.
    assert_eq!(
        (swapped.billed.disk_added, swapped.billed.disk_removed),
        (row(1000), row(1000))
    );
    assert_eq!(
        (
            swapped.billed.disk_from_market,
            swapped.billed.disk_freed,
            swapped.billed.disk_pooled,
            swapped.billed.disk_cost
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(disk_of(&chain, ALICE), before);
    let history = gql(
        &chain,
        r#"query { diskHistory(account: "alice", first: 10) { edges { node { diskMoved diskAdded diskRemoved diskFromMarket diskFreed diskPooled diskCostUnits reserved paid } } } }"#,
        &alice,
    )["diskHistory"]["edges"]
        .clone();
    let nodes: Vec<&Value> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["node"])
        .collect();
    println!("HISTORY {}", serde_json::to_string(&nodes).unwrap());
    assert_eq!(
        nodes.len(),
        2,
        "the row she stored, and the transaction that wrote as much as it removed"
    );
    let last = nodes[1];
    assert_eq!(last["diskMoved"], true);
    assert_eq!(
        (num(&last["diskAdded"]), num(&last["diskRemoved"])),
        (row(1000), row(1000))
    );
    assert_eq!(
        (
            num(&last["diskFromMarket"]),
            num(&last["diskFreed"]),
            num(&last["diskPooled"])
        ),
        (0, 0, 0)
    );
    assert_eq!(
        (num(&last["reserved"]), num(&last["paid"])),
        (before.reserved, before.paid)
    );
    // A transaction that stores nothing has no row.
    run(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    let count = gql(
        &chain,
        r#"query { diskHistory(account: "alice", first: 10) { edges { cursor } } }"#,
        &alice,
    )["diskHistory"]["edges"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(count, 2);
    // Bob has not asked: the same transaction of his emits no history event.
    run(&chain, vec![put(BOB, 3, 1000)]);
    billing_events(&chain);
    let his = super::helpers::push_actions(&chain, vec![swap(BOB, 3, 4)]);
    assert!(his.error.is_none(), "{:?}", his.error_text());
    let events = billing_events(&chain);
    assert_eq!(
        (events.ui.len(), events.history),
        (1, 0),
        "one UI event to him and nothing kept"
    );
    Ok(())
}
