//! THE PRICE ADJUSTERS ARE THIS SERVICE'S OWN (gofractally/psibase#2599).
//!
//! Three figures of this service follow an adjuster, a value that rises
//! while use is over a target and falls while it is under one: the price
//! of network bandwidth, the price of CPU and the surge multiplier of
//! disk. The adjusters were records of another service, `diff-adj`: this
//! service called it once a block for each of the three (the report of
//! the block's start) and once or more in every billed transaction for a
//! price, and `diff-adj` called `transact` each time for the block's
//! time. They are records in this service's own rows, moved by its own
//! code (`adjuster.rs`), with the time read from the node's status row.
//!
//! What is held here, on a chain:
//! * NO CALL IS MADE FOR AN ADJUSTER: not in a billed transaction, and
//!   none at all in the report of a block's start;
//! * THE THREE PRICES MOVE AS THEY DID: the figures of one run, block by
//!   block, are the figures the old service gave for the same run;
//! * THE OLD SERVICE IS NOT ON THE CHAIN the three prices move on;
//! * WHAT A PAGE READS STILL ANSWERS: a price, the thresholds and the
//!   rates, from the rows the setters write.
//!
//! The arithmetic itself is held in `adjuster.rs`'s own tests
//! (`tests/adjuster.rs`), which are the old service's.

use super::disk::{ask, buy, set_params, setup, surge, ALICE};
use super::helpers::{buy_fuel, push_actions, rows_under, ISSUER};
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::virtual_server::{DiskParams, SURGE_FLOOR};
use psibase::services::{nft, transact};
use psibase::{
    account, code_key, status_key, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain,
    CodeRow, DbId, InnerTraceEnum, MethodNumber, Push, RunMode, ServiceWrapper, StatusRow,
    TransactionTrace,
};
use serde_json::Value;

/// The account the adjusters were kept by.
const OLD: AccountNumber = account!("diff-adj");

/// A call: who called which service's which action.
type Call = (AccountNumber, AccountNumber, MethodNumber);

/// Every call of a trace, the actions the node itself started among them,
/// in the order they were made.
fn calls(trace: &TransactionTrace) -> Vec<Call> {
    fn walk(atrace: &ActionTrace, found: &mut Vec<Call>) {
        let action = &atrace.action;
        found.push((action.sender, action.service, action.method));
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, found);
            }
        }
    }
    let mut found = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut found);
    }
    found
}

fn told(calls: &[Call]) -> Vec<String> {
    calls
        .iter()
        .map(|(sender, service, method)| format!("{sender} => {service}::{method}"))
        .collect()
}

/// The calls that were made for an adjuster while another service kept
/// it: any call of that service or by it, any call this service makes of
/// the NFT service (it took each adjuster's NFT to itself), and this
/// service asking `transact` for the block.
fn for_an_adjuster(calls: &[Call]) -> Vec<Call> {
    let current_block = MethodNumber::from("currentBlock");
    calls
        .iter()
        .filter(|(sender, service, method)| {
            *service == OLD
                || *sender == OLD
                || (*sender == Wrapper::SERVICE && *service == nft::SERVICE)
                || (*sender == Wrapper::SERVICE
                    && *service == transact::SERVICE
                    && *method == current_block)
        })
        .copied()
        .collect()
}

fn gql(chain: &Chain, query: &str) -> Value {
    let reply: Value = chain.graphql(Wrapper::SERVICE, query).unwrap();
    assert!(reply["errors"].is_null(), "{query}: {}", reply["errors"]);
    reply["data"].clone()
}

fn num(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// What a page is told now: the price of a unit of network bandwidth, the
/// price of a unit of CPU, and the network's surge on disk in parts per
/// million of the curve's price.
fn prices(chain: &Chain) -> (u64, u64, u64) {
    let data = gql(
        chain,
        "query { networkPricing { pricePerUnit } cpuPricing { pricePerUnit } diskState { surgePpm } }",
    );
    (
        num(&data["networkPricing"]["pricePerUnit"]),
        num(&data["cpuPricing"]["pricePerUnit"]),
        num(&data["diskState"]["surgePpm"]),
    )
}

/// Fuel for the producer, whose account sends the settings: more than the
/// buffer it was started with, so that no setting below stops for want
/// of it.
fn fuel_the_setter(chain: &Chain, token: TID) {
    buy_fuel(chain, token, ISSUER, PRODUCER_ACCOUNT, 100_0000)
        .get()
        .unwrap();
}

/// Whether `account` holds code on the chain.
fn holds_code(chain: &Chain, account: AccountNumber) -> bool {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(account))
        .unwrap()
        .is_some_and(|code| code.codeHash != [0u8; 32])
}

// A BILLED TRANSACTION MAKES NO CALL FOR AN ADJUSTER. It reads the price
// of CPU where its time limit is set and where its time is charged, the
// price of bandwidth where its bytes are charged, and both where an
// account's buffer is counted (`conf_buffer` goes there): each was a call
// of the old service, and under it a call of `transact`.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_billed_transaction_makes_no_call_for_an_adjuster(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    chain.start_block();
    let trace = push_actions(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let all = calls(&trace);
    // (It is a billed transaction's trace that is looked at: `transact`
    // charged its bytes and its time.)
    for charged in ["useNetSys", "useCpuSys"] {
        assert!(
            all.contains(&(
                transact::SERVICE,
                Wrapper::SERVICE,
                MethodNumber::from(charged)
            )),
            "{charged} is not in the trace: {:?}",
            told(&all)
        );
    }
    let found = for_an_adjuster(&all);
    assert!(
        found.is_empty(),
        "calls for an adjuster in a billed transaction: {:?}",
        told(&found)
    );
    Ok(())
}

// THE REPORT OF A BLOCK'S START CALLS NOBODY. `transact` calls
// `notifyBlock` at each block's start, inside a transaction of the node's
// own whose trace the tester does not hand out. So the same action is run
// here once more in the block, from `transact`, as a trial run that may
// write (the tester's `run_action`): what is looked at is every call made
// under it. The three adjusters are moved in it; each was a call of the
// old service, which called `transact`.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_report_of_a_block_calls_nobody(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    // A block with a billed transaction in it, then the block whose
    // report takes that one's use in.
    chain.start_block();
    let trace = push_actions(&chain, vec![buy(ALICE, 3000)]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    chain.start_block();
    let block = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .expect("the status row")
        .current
        .blockNum;
    let report = chain.run_action(
        RunMode::SPECULATIVE,
        false,
        Wrapper::pack_from(transact::SERVICE).notifyBlock(block),
    );
    assert!(report.error.is_none(), "{:?}", report.error_text());
    let all = calls(&report);
    assert_eq!(
        all.first(),
        Some(&(
            transact::SERVICE,
            Wrapper::SERVICE,
            MethodNumber::from("notifyBlock")
        )),
        "the report itself"
    );
    assert!(
        all.len() == 1,
        "the report of a block's start made calls: {:?}",
        told(&all[1..])
    );
    Ok(())
}

// THE THREE PRICES MOVE AS THEY DID, ON A CHAIN WITHOUT THE OLD SERVICE.
//
// The settings are made steep, so that six busy blocks move all three and
// the quiet blocks after them bring them down again:
// * every figure is averaged over one block (disk: two);
// * bandwidth and CPU are congested above 2 parts per million of a
//   block's capacity and idle below 1, so that one transaction in a block
//   is congestion and an empty block is idle;
// * bandwidth doubles in 24 seconds of congestion and halves in 3 of
//   idle (a transaction is some tens of steps: a busy block about
//   doubles the price);
// * CPU rises at the least rate there is (1 part per million a step) and
//   halves in a second. A transaction's time is not the same from run to
//   run, so CPU is set where its time does not matter: at that rate the
//   steps of a block come to less than the least move, which is 1, and a
//   block of congestion raises the price by exactly 1, for any time from
//   3 parts per million of a block's capacity (588 ns of 196 ms) up to
//   86 in a hundred of it (the last rise here is from 6: a third of the
//   parts per million is the number of steps, and
//   6 x 1.000001^steps < 8 while that is under 287,682);
// * disk is congested above 256 bytes a block taken from the market,
//   doubles in 20 seconds and halves in 10.
//
// Then, block by block: a block starts (its report moves the three), the
// three are read as a page reads them, and in each of the first six
// blocks alice reserves 3000 bytes of disk (a billed transaction: bytes,
// time, and bytes taken from the market). A page is answered from the
// rows of the last block made, as of a second after it (the tester
// answers a query in a block of its own, begun on the last block made
// and thrown away): what a page is told when a block has started is how
// the block before left the three, with the windows run out since taken
// in. The multiplier of disk is read from the row beside it, in the
// block being built: after its report.
//
// Bandwidth and disk are counted from the bytes of the transactions and
// the bytes taken, which are the same in every run: their figures are
// pinned, and they are what the old service gave for this run (they were
// taken from a run of this test on a chain that still had that service,
// where the test failed only where it looks for the service's absence).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_three_prices_move_as_they_did_without_the_old_service(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    fuel_the_setter(&chain, token);
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);

    // The settings. The thresholds of bandwidth come last: from there on
    // every transaction is congestion, the producer's own among them.
    own().net_blocks_avg(1).get()?;
    own().cpu_blocks_avg(1).get()?;
    own().cpu_rates(1_000_000, 1).get()?;
    set_params(
        &chain,
        DiskParams {
            surge_target_rate: 256,
            surge_blocks_avg: 2,
            surge_idle_ppm: 500_000,
            surge_congested_ppm: 1_000_000,
            surge_doubling_sec: 20,
            surge_halving_sec: 10,
            acct_factor_ppm: 0,
            ..DiskParams::default()
        },
    );
    own().cpu_thresholds(1, 2).get()?;
    own().net_rates(24, 3).get()?;
    own().net_thresholds(1, 2).get()?;
    // (Lowering the thresholds under the use already counted is one step
    // up at once, and the block of the transaction that lowered them is
    // congestion: this is the price in the block after it.)
    let after_thresholds = prices(&chain).0;
    println!("BANDWIDTH after its thresholds were lowered: {after_thresholds}");

    // Quiet blocks, until all three are at rest.
    for _ in 0..80 {
        chain.start_block();
    }
    assert_eq!(
        prices(&chain),
        (1, 1, 0),
        "at rest before the run: both prices at their floor and no surge"
    );
    assert_eq!(surge(&chain).multiplier, SURGE_FLOOR);

    const BUSY: usize = 6;
    const BLOCKS: usize = 30;
    let (mut net, mut cpu, mut disk) = (Vec::new(), Vec::new(), Vec::new());
    let mut multiplier = Vec::new();
    for block in 0..BLOCKS {
        chain.start_block();
        let (net_price, cpu_price, surge_ppm) = prices(&chain);
        net.push(net_price);
        cpu.push(cpu_price);
        disk.push(surge_ppm);
        multiplier.push(surge(&chain).multiplier);
        if block < BUSY {
            let trace = push_actions(&chain, vec![buy(ALICE, 3000)]);
            assert!(
                trace.error.is_none(),
                "block {block}: {:?}",
                trace.error_text()
            );
        }
    }
    println!("BANDWIDTH price a page is told, block by block: {net:?}");
    println!("CPU price a page is told, block by block: {cpu:?}");
    println!("DISK surge (ppm) a page is told, block by block: {disk:?}");
    println!("DISK multiplier of the row, block by block: {multiplier:?}");

    // THE SURGE A PAGE IS TOLD, in parts per million: THE FIGURES A PAGE
    // WAS TOLD IN THE OLD SERVICE'S RUN. (They are the multiplier of the
    // row as the block before left it, less the floor: the figures
    // further down, a block later. Both lists are written out, so that
    // neither reading of the chain is held to the other.)
    assert_eq!(
        disk,
        [
            0, 0, 0, 185_719, 611_199, 1_265_234, 2_295_136, 3_959_411, 6_214_238, 7_850_521,
            8_802_978, 9_142_719, 9_494_235, 9_494_235, 8_766_827, 8_089_839, 7_459_776, 6_873_386,
            6_327_642, 5_819_726, 5_347_016, 4_907_072, 4_497_623, 4_116_555, 3_761_900, 3_431_828,
            3_124_635, 2_838_735, 2_572_653, 2_325_014,
        ]
    );

    // BANDWIDTH: up after each busy block, and down again when the blocks
    // are empty. THE FIGURES THE OLD SERVICE GAVE FOR THIS RUN.
    assert_eq!(after_thresholds, 2);
    assert_eq!(
        net,
        [
            1, 1, 2, 3, 4, 5, 7, 9, 6, 4, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
            1
        ]
    );

    // CPU: up by the least move after each busy block. Then down, by
    // 0.693147 of itself a window: 7 to 2 to the floor. Whether the first
    // window that runs out after the last increase counts as idle
    // depends on the remainder that increase left of the time used, so
    // the fall shows in the block numbered 8 or in the next; from the one
    // numbered 10 the price is at its floor.
    assert_eq!(cpu[..=BUSY + 1], [1, 1, 2, 3, 4, 5, 6, 7], "{cpu:?}");
    assert!(
        [(7, 2), (2, 1)].contains(&(cpu[BUSY + 2], cpu[BUSY + 3])),
        "{cpu:?}"
    );
    assert!(cpu[BUSY + 4..].iter().all(|price| *price == 1), "{cpu:?}");

    // DISK: a rush in a block is averaged at the start of the next and is
    // in the fee from the one after; it goes on rising while the average
    // is over the target, and falls when growth is flat. THE FIGURES THE
    // OLD SERVICE GAVE FOR THIS RUN.
    assert_eq!(
        multiplier,
        [
            1_000_000, 1_000_000, 1_185_719, 1_611_199, 2_265_234, 3_295_136, 4_959_411, 7_214_238,
            8_850_521, 9_802_978, 10_142_719, 10_494_235, 10_494_235, 9_766_827, 9_089_839,
            8_459_776, 7_873_386, 7_327_642, 6_819_726, 6_347_016, 5_907_072, 5_497_623, 5_116_555,
            4_761_900, 4_431_828, 4_124_635, 3_838_735, 3_572_653, 3_325_014, 3_094_540,
        ]
    );

    // THE OLD SERVICE IS NOT ON THIS CHAIN: its account holds no code and
    // it has no row. (The same reading finds this service's code.)
    assert!(holds_code(&chain, Wrapper::SERVICE));
    assert!(
        !holds_code(&chain, OLD),
        "the account {OLD} holds code on this chain"
    );
    assert!(
        rows_under(&chain, &psio::to_key(&OLD)).is_empty(),
        "{OLD} has rows on this chain"
    );

    // AND THIS SERVICE KEEPS NOTHING WITH THE NFT SERVICE. Each adjuster
    // of the old service was owned by an NFT, and this service had set
    // itself, there, to take NFTs by hand, for those three. It holds no
    // NFT now, and sets nothing: the NFT service's table of such
    // settings (its table 2, keyed by the account) has no row of this
    // service. (The same reading finds the row of an account that does
    // set one.)
    let setting_with_nft = |account: AccountNumber| {
        let mut key = psio::to_key(&(nft::SERVICE, 2u16));
        key.push(0);
        key.extend(psio::to_key(&account));
        chain.kv_get_bytes(DbId::Service, &key)
    };
    nft::Wrapper::push_from(&chain, ALICE)
        .setAutoDebit(Some(false))
        .get()?;
    assert!(setting_with_nft(ALICE).is_some());
    assert!(
        setting_with_nft(Wrapper::SERVICE).is_none(),
        "{} keeps a setting with the NFT service",
        Wrapper::SERVICE
    );
    Ok(())
}

// WHAT A PAGE READS STILL ANSWERS, FROM THE ROWS THE SETTERS WRITE: the
// price of a unit, the thresholds and the rates of bandwidth and of CPU
// (`networkPricing`, `cpuPricing`: the Resources page, the Config app,
// the explorer), and the two actions that quote a cost.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_price_and_its_settings_are_told_as_the_setters_left_them(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    fuel_the_setter(&chain, token);
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);
    let read = || {
        gql(
            &chain,
            "query { networkPricing { pricePerUnit billableUnit doublingTimeSec halvingTimeSec thresholds { idlePct congestedPct } } cpuPricing { pricePerUnit billableUnit doublingTimeSec halvingTimeSec thresholds { idlePct congestedPct } } }",
        )
    };
    let settings = |of: &Value| {
        (
            of["thresholds"]["idlePct"].as_str().unwrap().to_string(),
            of["thresholds"]["congestedPct"]
                .as_str()
                .unwrap()
                .to_string(),
            num(&of["doublingTimeSec"]),
            num(&of["halvingTimeSec"]),
        )
    };
    let as_made = ("45.0000".to_string(), "55.0000".to_string(), 600, 1800);

    // As `init` made them.
    let told = read();
    assert_eq!(settings(&told["networkPricing"]), as_made);
    assert_eq!(settings(&told["cpuPricing"]), as_made);

    // Each setter moves its own resource's and not the other's.
    own().net_thresholds(100_000, 200_000).get()?;
    let told = read();
    assert_eq!(
        settings(&told["networkPricing"]),
        ("10.0000".to_string(), "20.0000".to_string(), 600, 1800)
    );
    assert_eq!(settings(&told["cpuPricing"]), as_made);
    own().cpu_thresholds(300_000, 400_000).get()?;
    own().cpu_rates(300, 900).get()?;
    let told = read();
    assert_eq!(
        settings(&told["networkPricing"]),
        ("10.0000".to_string(), "20.0000".to_string(), 600, 1800)
    );
    assert_eq!(
        settings(&told["cpuPricing"]),
        ("30.0000".to_string(), "40.0000".to_string(), 300, 900)
    );

    // The price a page is told is the price the two quotes are made at:
    // one unit of each costs it. (Under these thresholds nothing here is
    // congestion: both are at their floor.)
    let (net, cpu) = (&told["networkPricing"], &told["cpuPricing"]);
    assert_eq!(
        (num(&net["pricePerUnit"]), num(&cpu["pricePerUnit"])),
        (1, 1)
    );
    let unit_bytes = num(&net["billableUnit"]) / 8;
    assert_eq!(
        ask::<Quantity>(&chain, Wrapper::pack_from(ALICE).get_net_cost(unit_bytes)).value,
        num(&net["pricePerUnit"])
    );
    assert_eq!(
        ask::<Quantity>(
            &chain,
            Wrapper::pack_from(ALICE).get_cpu_cost(num(&cpu["billableUnit"]))
        )
        .value,
        num(&cpu["pricePerUnit"])
    );
    Ok(())
}

// A DOUBLING OR HALVING TIME THAT WOULD NEVER MOVE THE PRICE IS REFUSED,
// in words that say the longest there is
// (gofractally/psibase#3403). A rate is kept in whole parts per million a
// second, made from the time as 693147 / time, rounded to the nearest:
// 1,386,294 seconds (some 16 days) is the longest time that still makes
// 1, and any longer makes 0. With a rate of 0 for its fall a price, once
// risen, would stay where it is for good; with a rate of 0 for its rise
// it would never answer congestion. Each setter refuses such a time for
// each of the two: of bandwidth and of CPU (one check, two actions), and
// of the disk's surge. And each takes the longest for both, and tells
// them as they were set.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_doubling_or_halving_time_that_would_never_move_the_price_is_refused(
    chain: Chain,
) -> Result<(), psibase::Error> {
    const LONGEST: u32 = 1_386_294;
    let token = setup(&chain);
    fuel_the_setter(&chain, token);
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);
    let surge_times = |doubling: u32, halving: u32| DiskParams {
        surge_doubling_sec: doubling,
        surge_halving_sec: halving,
        ..DiskParams::default()
    };

    // All are asked before any is looked at, so that a setter that takes
    // such a time shows beside the others. Each is refused in the words
    // of the rate that would be 0: `raise` or `lower`.
    let too_long = [
        (
            "net_rates, doubling",
            "raise",
            own().net_rates(LONGEST + 1, 1800).trace,
        ),
        (
            "net_rates, halving",
            "lower",
            own().net_rates(600, LONGEST + 1).trace,
        ),
        (
            "cpu_rates, doubling",
            "raise",
            own().cpu_rates(LONGEST + 1, 1800).trace,
        ),
        (
            "cpu_rates, halving",
            "lower",
            own().cpu_rates(600, LONGEST + 1).trace,
        ),
        (
            "set_disk_params, doubling",
            "raise",
            own().set_disk_params(surge_times(LONGEST + 1, 3600)).trace,
        ),
        (
            "set_disk_params, halving",
            "lower",
            own()
                .set_disk_params(surge_times(14_400, LONGEST + 1))
                .trace,
        ),
    ]
    .map(|(setter, way, trace)| (setter, way, trace.error_text().unwrap_or_default()));
    println!("A TIME OF {} s: {too_long:#?}", LONGEST + 1);
    let taken: Vec<&str> = too_long
        .iter()
        .filter(|(_, way, words)| {
            !(words.contains("at most 1386294 seconds") && words.contains(&format!("never {way}")))
        })
        .map(|(setter, _, _)| *setter)
        .collect();
    assert!(
        taken.is_empty(),
        "not refused in those words: {taken:?}: {too_long:#?}"
    );

    // The longest is taken by each, for both times, and told.
    own().net_rates(LONGEST, LONGEST).get()?;
    own().cpu_rates(LONGEST, LONGEST).get()?;
    set_params(&chain, surge_times(LONGEST, LONGEST));
    let told = gql(
        &chain,
        "query { networkPricing { doublingTimeSec halvingTimeSec } cpuPricing { doublingTimeSec halvingTimeSec } diskParams { surgeDoublingSec surgeHalvingSec } }",
    );
    let longest = LONGEST as u64;
    assert_eq!(
        [
            num(&told["networkPricing"]["doublingTimeSec"]),
            num(&told["networkPricing"]["halvingTimeSec"]),
            num(&told["cpuPricing"]["doublingTimeSec"]),
            num(&told["cpuPricing"]["halvingTimeSec"]),
            num(&told["diskParams"]["surgeDoublingSec"]),
            num(&told["diskParams"]["surgeHalvingSec"]),
        ],
        [longest; 6]
    );
    Ok(())
}
