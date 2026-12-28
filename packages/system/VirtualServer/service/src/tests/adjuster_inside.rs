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
//! NOBODY REPORTS A BLOCK'S START TO THIS SERVICE ANY MORE
//! (gofractally/psibase#3478): the figures are kept with the block they
//! are of, and the first billed transaction of a later block brings them
//! up to it, as the starts of the blocks in between would have left
//! them. A read in between is told the same figures and stores nothing.
//!
//! What is held here, on a chain:
//! * NO CALL IS MADE FOR AN ADJUSTER: not in a billed transaction, and
//!   none at all where the figures are brought up to a block;
//! * A BLOCK'S START WRITES NOTHING OF THIS SERVICE'S: its rows are
//!   those of the last block with a billed transaction until the next;
//! * THE THREE PRICES MOVE AS THEY DID: the figures of one run, block by
//!   block, are the figures the old service gave for the same run;
//! * THE OLD SERVICE IS NOT ON THE CHAIN the three prices move on;
//! * WHAT A PAGE READS STILL ANSWERS: a price, the thresholds and the
//!   rates, from the rows the setters write;
//! * A FALL IS NEVER LONGER THAN THE SETTERS LET IT BE: a halving time
//!   at whose rate a value would need more than 200,000 rounds to fall
//!   from the largest there is to its floor is refused, and the first
//!   billed transaction after a quiet time long enough for all three
//!   to fall that far is applied.
//!
//! The arithmetic itself is held in `adjuster.rs`'s own tests
//! (`tests/adjuster.rs`), which are the old service's.

use super::disk::{ask, block_being_built, buy, pricing, set_params, setup, surge, ALICE, BOB};
use super::helpers::{buy_fuel, push_actions, rows_under, ISSUER};
use crate::tables::tables::{CapacityPricingTable, RateLimitPricingTable};
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::virtual_server::{DiskParams, SURGE_FLOOR};
use psibase::services::{nft, transact};
use psibase::{
    account, code_key, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain, CodeRow, DbId,
    InnerTraceEnum, MethodNumber, MicroSeconds, Push, ServiceWrapper, Table, TransactionTrace,
};
use serde_json::Value;

/// The account the adjusters were kept by.
const OLD: AccountNumber = account!("diff-adj");

/// A call: who called which service's which action.
type Call = (AccountNumber, AccountNumber, MethodNumber);

fn walk(atrace: &ActionTrace, found: &mut Vec<Call>) {
    let action = &atrace.action;
    found.push((action.sender, action.service, action.method));
    for inner in &atrace.inner_traces {
        if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
            walk(child, found);
        }
    }
}

/// Every call of a trace, the actions the node itself started among them,
/// in the order they were made.
fn calls(trace: &TransactionTrace) -> Vec<Call> {
    let mut found = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut found);
    }
    found
}

/// The first call of a trace that is `call`, with every call made under
/// it, in the order they were made: itself first. Nothing: the trace has
/// no such call.
fn calls_under(trace: &TransactionTrace, call: Call) -> Option<Vec<Call>> {
    fn find(atrace: &ActionTrace, call: Call) -> Option<Vec<Call>> {
        let action = &atrace.action;
        if (action.sender, action.service, action.method) == call {
            let mut found = Vec::new();
            walk(atrace, &mut found);
            return Some(found);
        }
        atrace
            .inner_traces
            .iter()
            .find_map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(child) => find(child, call),
                _ => None,
            })
    }
    trace
        .action_traces
        .iter()
        .find_map(|atrace| find(atrace, call))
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
    // started it with the service, where its time limit is set, and
    // ended it, where its bytes and its time are charged.)
    for billed in ["startTransaction", "endTransaction"] {
        assert!(
            all.contains(&(
                transact::SERVICE,
                Wrapper::SERVICE,
                MethodNumber::from(billed)
            )),
            "{billed} is not in the trace: {:?}",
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

// A BLOCK'S START WRITES NOTHING OF THIS SERVICE'S, AND THE FIRST BILLED
// TRANSACTION OF A BLOCK BRINGS THE FIGURES UP TO IT, CALLING NOBODY.
// `transact` reports no block's start (gofractally/psibase#3478). The
// first call it makes of this service in a transaction (`startTransaction`)
// finds the figures of an earlier block and moves them: the three
// adjusters among them, each of which was a call of the old service,
// which called `transact`. What is looked at is the rows as they are
// kept, and every call made under that first call.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_blocks_first_billed_transaction_moves_the_figures_and_calls_nobody(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    // A block with a billed transaction in it: the figures are of that
    // block from then on, with what she took from the market counted.
    chain.start_block();
    let trace = push_actions(&chain, vec![buy(ALICE, 3000)]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let busy = block_being_built(&chain);
    let kept = surge(&chain);
    assert_eq!(
        kept.block, busy,
        "a billed transaction leaves the figures at its block"
    );
    assert!(kept.taken >= 3000, "{kept:?}");

    // Two blocks start, and nothing is written: the rows are those of the
    // block with the transaction in it.
    chain.start_block();
    chain.start_block();
    let now = block_being_built(&chain);
    assert_eq!(now, busy + 2);
    assert_eq!(
        surge(&chain),
        kept,
        "a block's start writes nothing of this service's"
    );

    // The first billed transaction of the block. The first call anybody
    // makes of this service in it is the one that moves the figures, and
    // nobody is called under it. (The same call names the payer and
    // answers her limit: her fuel affords a block's CPU, so her escrow is
    // not looked at and the token service is not entered there either.)
    let trace = push_actions(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let all = calls(&trace);
    let first = (
        transact::SERVICE,
        Wrapper::SERVICE,
        MethodNumber::from("startTransaction"),
    );
    assert_eq!(
        all.iter()
            .find(|(_, service, _)| *service == Wrapper::SERVICE),
        Some(&first),
        "the first call of the service in a billed transaction: {:?}",
        told(&all)
    );
    let under = calls_under(&trace, first).expect("the call is in the trace");
    assert!(
        under.len() == 1,
        "bringing the figures up to the block made calls: {:?}",
        told(&under[1..])
    );
    let found = for_an_adjuster(&all);
    assert!(
        found.is_empty(),
        "calls for an adjuster in the transaction that moved the figures: {:?}",
        told(&found)
    );

    // The figures are of the block being built, AS THE TWO BLOCKS' STARTS
    // WOULD HAVE LEFT THEM: what she took entered the average at the first
    // (over `blocks_avg` blocks), and a block in which nothing was taken
    // at the second.
    let moved = surge(&chain);
    assert_eq!(moved.block, now, "the figures are of the block being built");
    let n = kept.blocks_avg as u128;
    let first_start = (kept.taken.max(0) as u128 + (n - 1) * kept.avg_taken as u128) / n;
    let second_start = (n - 1) * first_start / n;
    assert!(first_start > 0 && second_start > 0, "{kept:?}");
    assert_eq!(moved.avg_taken as u128, second_start, "{kept:?} {moved:?}");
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
// Then, block by block: a block starts, the three are read as a page
// reads them, and in each of the first six blocks alice reserves 3000
// bytes of disk (a billed transaction: bytes, time, and bytes taken from
// the market). A page is answered from the rows of the last block made,
// in a block of its own that the tester begins on it, a second later,
// and throws away: the block a page is answered in has the number and
// the time of the block being built.
//
// Bandwidth and disk are counted from the bytes of the transactions and
// the bytes taken, which are the same in every run: their figures are
// pinned, and they are what the old service gave for this run (they were
// taken from a run of this test on a chain that still had that service,
// where the test failed only where it looks for the service's absence).
// NONE OF THEM IS MADE AGAIN. They were taken while every block's start
// was reported to this service, and are held to what a page is told now
// through the relation between the two, which is this.
//
// WHAT A PAGE WAS TOLD THEN, in the block numbered `i`: the three as the
// start of the block before (`i - 1`) had left them, which is how the
// rows of the last block made stood, with the windows run out by the
// page's own time taken in. WHAT A PAGE IS TOLD NOW: the three as the
// start of the block `i` itself leaves them, because the rows of the
// last block made are brought up to the block the page is answered in.
//
// * A PRICE (bandwidth, CPU) is an adjuster's value at the page's time.
//   The start of block `i` takes the windows run out in, as the page of
//   then did by itself, and counts the use of block `i - 1`. Where that
//   use raises the price, the page of now shows the rise and the page of
//   then showed it a block later (a rise starts the adjuster's window
//   again, so no time has run out for the page of the block after). So:
//   IN A BLOCK THAT FOLLOWS A BUSY ONE (the blocks numbered 1 to `BUSY`
//   here) A PAGE IS TOLD WHAT IT WAS TOLD ONE BLOCK LATER; IN EVERY
//   OTHER BLOCK, WHAT IT WAS TOLD IN THAT BLOCK (`told_now`).
// * THE SURGE is not a value at a time: it is the multiplier the
//   controller answered at a block's start, kept. A page was told the
//   one kept at the start of block `i - 1` and is told the one of block
//   `i`: EVERY FIGURE ONE BLOCK SOONER. The multipliers pinned are those
//   of the row in the block being built, after its start: what a page is
//   told now, less the floor.
//
// (A figure brought up one block too far, or one too few, breaks both:
// the lists below would be the lists of then, or of two blocks on.)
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
    // up at once, to 2, and the block of the transaction that lowered
    // them is congestion, which is one more: this is the price in the
    // block after it, where a page is told now of the rise that follows
    // a busy block.)
    let after_thresholds = prices(&chain).0;
    println!("BANDWIDTH after its thresholds were lowered: {after_thresholds}");

    // Quiet blocks, until all three are at rest.
    for _ in 0..80 {
        chain.start_block();
    }
    // (No surge: the multiplier is at its floor.)
    assert_eq!(
        prices(&chain),
        (1, 1, 0),
        "at rest before the run: both prices at their floor and no surge"
    );

    const BUSY: usize = 6;
    const BLOCKS: usize = 30;
    // A price a page is told now, from the list of what it was told while
    // every block's start was reported: see the relation above the test.
    let told_now = |then: &[u64]| -> Vec<u64> {
        (0..then.len().min(BLOCKS))
            .map(|i| {
                if (1..=BUSY).contains(&i) {
                    then[i + 1]
                } else {
                    then[i]
                }
            })
            .collect()
    };
    let (mut net, mut cpu, mut disk) = (Vec::new(), Vec::new(), Vec::new());
    // The multiplier of the row, in the blocks that have a transaction:
    // read after it, when the row is of the block being built.
    let mut multiplier = Vec::new();
    for block in 0..BLOCKS {
        chain.start_block();
        let (net_price, cpu_price, surge_ppm) = prices(&chain);
        net.push(net_price);
        cpu.push(cpu_price);
        disk.push(surge_ppm);
        if block < BUSY {
            let trace = push_actions(&chain, vec![buy(ALICE, 3000)]);
            assert!(
                trace.error.is_none(),
                "block {block}: {:?}",
                trace.error_text()
            );
            multiplier.push(surge(&chain).multiplier);
        }
    }
    println!("BANDWIDTH price a page is told, block by block: {net:?}");
    println!("CPU price a page is told, block by block: {cpu:?}");
    println!("DISK surge (ppm) a page is told, block by block: {disk:?}");
    println!("DISK multiplier of the row, in the blocks with a transaction: {multiplier:?}");

    // DISK: a rush in a block is averaged at the start of the next and is
    // in the fee from the one after; it goes on rising while the average
    // is over the target, and falls when growth is flat. THE FIGURES THE
    // OLD SERVICE GAVE FOR THIS RUN: the multiplier of the row in the
    // block being built, after its start, block by block.
    const MULTIPLIER: [u64; BLOCKS] = [
        1_000_000, 1_000_000, 1_185_719, 1_611_199, 2_265_234, 3_295_136, 4_959_411, 7_214_238,
        8_850_521, 9_802_978, 10_142_719, 10_494_235, 10_494_235, 9_766_827, 9_089_839, 8_459_776,
        7_873_386, 7_327_642, 6_819_726, 6_347_016, 5_907_072, 5_497_623, 5_116_555, 4_761_900,
        4_431_828, 4_124_635, 3_838_735, 3_572_653, 3_325_014, 3_094_540,
    ];
    // THE SURGE A PAGE WAS TOLD IN THE OLD SERVICE'S RUN, in parts per
    // million: the multiplier of the row as the block before left it,
    // less the floor.
    const SURGE_TOLD_THEN: [u64; BLOCKS] = [
        0, 0, 0, 185_719, 611_199, 1_265_234, 2_295_136, 3_959_411, 6_214_238, 7_850_521,
        8_802_978, 9_142_719, 9_494_235, 9_494_235, 8_766_827, 8_089_839, 7_459_776, 6_873_386,
        6_327_642, 5_819_726, 5_347_016, 4_907_072, 4_497_623, 4_116_555, 3_761_900, 3_431_828,
        3_124_635, 2_838_735, 2_572_653, 2_325_014,
    ];
    // A PAGE IS TOLD THE SURGE OF THE BLOCK BEING BUILT: the multiplier
    // pinned for that block, less the floor...
    assert_eq!(
        disk,
        MULTIPLIER.map(|multiplier| multiplier - SURGE_FLOOR),
        "the surge a page is told is the multiplier of its block, less the floor"
    );
    // ...which is what a page was told one block later.
    assert_eq!(
        disk[..BLOCKS - 1],
        SURGE_TOLD_THEN[1..],
        "every figure a block sooner than a page was told it"
    );
    // And the row itself, where a transaction has brought it up to its
    // block: the same multipliers, by another reading of the chain.
    assert_eq!(multiplier, MULTIPLIER[..BUSY]);

    // BANDWIDTH: up after each busy block, and down again when the blocks
    // are empty. THE FIGURES THE OLD SERVICE GAVE FOR THIS RUN, as a page
    // was told them.
    // (The page after the thresholds were lowered follows a busy block:
    // it was told 2 then, and the rise of that block one block later. By
    // the relation above the test it is told that rise now.)
    assert_eq!(after_thresholds, 3);
    const NET_TOLD_THEN: [u64; BLOCKS] = [
        1, 1, 2, 3, 4, 5, 7, 9, 6, 4, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    ];
    assert_eq!(
        net,
        told_now(&NET_TOLD_THEN),
        "a rise shows in the block after the busy one, a block sooner than it did"
    );

    // CPU: up by the least move after each busy block. Then down, by
    // 0.693147 of itself a window: 7 to 2 to the floor. Whether the first
    // window that runs out after the last increase counts as idle
    // depends on the remainder that increase left of the time used, so
    // the fall shows in the block numbered 8 or in the next; from the one
    // numbered 10 the price is at its floor. (THE FIGURES OF THEN, as far
    // as they are the same in every run; the two blocks after them are
    // not blocks that follow a busy one, and are told as they were.)
    const CPU_TOLD_THEN: [u64; BUSY + 2] = [1, 1, 2, 3, 4, 5, 6, 7];
    assert_eq!(cpu[..=BUSY + 1], told_now(&CPU_TOLD_THEN), "{cpu:?}");
    assert!(
        [(7, 2), (2, 1)].contains(&(cpu[BUSY + 2], cpu[BUSY + 3])),
        "{cpu:?}"
    );
    assert!(cpu[BUSY + 4..].iter().all(|price| *price == 1), "{cpu:?}");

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
// of the disk's surge. And each takes the longest as a doubling time,
// and tells it as it was set. (A halving time is held to far less, by
// the rounds a fall may take: the next test.)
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

    // The longest is taken by each as a doubling time, and told.
    own().net_rates(LONGEST, 1800).get()?;
    own().cpu_rates(LONGEST, 1800).get()?;
    set_params(&chain, surge_times(LONGEST, 3600));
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
        [longest, 1800, longest, 1800, longest, 3600]
    );
    Ok(())
}

/// The longest halving times the setters take: of a price (its floor is
/// 1) and of the disk surge (its floor is 1,000,000). At the rates they
/// make, 182 and 153 parts per million a second, the largest value there
/// is falls to the floor in 199,580 and 199,610 rounds; a second more
/// makes 181 and 152, which need more than the 200,000 a fall may take
/// (`adjuster::MAX_FALL_ROUNDS`; the counts are held with no chain, by
/// `tests/roll.rs`).
const LONGEST_PRICE_HALVING: u32 = 3_818;
const LONGEST_SURGE_HALVING: u32 = 4_545;

// A HALVING TIME AT WHOSE RATE A FALL WOULD TAKE TOO LONG IS REFUSED, in
// words that say what falls and how many steps it may take
// (gofractally/psibase#3478). A value falls in a loop of one round a
// second of quiet time, where the figures of a block are brought up: in
// the first billed transaction of a block, under `transact`'s run limit.
// After a long quiet time the loop runs until the value is at its floor,
// and at a rate slow enough it would outrun the limit and fail every
// billed transaction from then on. So each setter of a halving time asks
// what the worst fall at its rate counts to, from the largest value there
// is to the floor of the record, and refuses one that passes 200,000
// rounds: of bandwidth and of CPU (one check, two actions), and of the
// disk's surge. And each takes the longest that does not, and tells it as
// it was set.
//
// FAULTS this fails from: a setter that does not ask; a bound that moved
// without these figures (the longest taken would be refused, or a second
// more taken).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_halving_time_whose_fall_would_take_too_long_is_refused(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    fuel_the_setter(&chain, token);
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);
    let surge_halving = |halving: u32| DiskParams {
        surge_halving_sec: halving,
        ..DiskParams::default()
    };

    // All are asked before any is looked at, so that a setter that takes
    // such a time shows beside the others.
    let too_slow = [
        (
            "net_rates",
            "halving time must be short enough that the price falls",
            own().net_rates(600, LONGEST_PRICE_HALVING + 1).trace,
        ),
        (
            "cpu_rates",
            "halving time must be short enough that the price falls",
            own().cpu_rates(600, LONGEST_PRICE_HALVING + 1).trace,
        ),
        (
            "set_disk_params",
            "surge_halving_sec must be short enough that the surge falls",
            own()
                .set_disk_params(surge_halving(LONGEST_SURGE_HALVING + 1))
                .trace,
        ),
    ]
    .map(|(setter, words, trace)| (setter, words, trace.error_text().unwrap_or_default()));
    println!("A HALVING TIME A SECOND TOO LONG: {too_slow:#?}");
    let taken: Vec<&str> = too_slow
        .iter()
        .filter(|(_, words, error)| {
            !(error.contains(words)
                && error.contains("from its highest to its lowest in at most 200000 steps"))
        })
        .map(|(setter, _, _)| *setter)
        .collect();
    assert!(
        taken.is_empty(),
        "not refused in those words: {taken:?}: {too_slow:#?}"
    );

    // The longest is taken by each, and told.
    own().net_rates(600, LONGEST_PRICE_HALVING).get()?;
    own().cpu_rates(600, LONGEST_PRICE_HALVING).get()?;
    set_params(&chain, surge_halving(LONGEST_SURGE_HALVING));
    let told = gql(
        &chain,
        "query { networkPricing { halvingTimeSec } cpuPricing { halvingTimeSec } diskParams { surgeHalvingSec } }",
    );
    assert_eq!(
        [
            num(&told["networkPricing"]["halvingTimeSec"]),
            num(&told["cpuPricing"]["halvingTimeSec"]),
            num(&told["diskParams"]["surgeHalvingSec"]),
        ],
        [
            LONGEST_PRICE_HALVING as u64,
            LONGEST_PRICE_HALVING as u64,
            LONGEST_SURGE_HALVING as u64
        ]
    );
    Ok(())
}

// THE FIRST BILLED TRANSACTION AFTER THE THREE LONGEST FALLS THERE ARE IS
// APPLIED, AND WHAT IT TOOK IS PRINTED (gofractally/psibase#3478). The
// three halving times are the longest the setters take, the three values
// are the largest there is, and the quiet time is long enough for each to
// fall all the way: bandwidth and CPU 199,580 rounds each and the surge
// 199,610, and one round more each, in the one call that brings the
// figures up (`startTransaction`), before anything else of the transaction
// runs. The transaction is applied, the three are at their floor after
// it, and its time is printed beside that of the block's second billed
// transaction, which brings nothing up.
//
// HOW THE THREE VALUES COME TO BE THE LARGEST THERE IS: written raw. No
// run of blocks takes a price to 2^64 - 1 and leaves a chain on which
// the next transaction can be paid for. So the three records are written
// as no setter writes them, in the chain's state directly between two
// blocks (`kv_put_bytes`, `commit_state`): each value at the largest,
// with no use counted and none averaged, so that every block passed is a
// quiet one. They are then read back as the service keeps them, so that a
// key that is not the row's fails here.
//
// WHAT THIS DOES NOT SHOW: that the time is under `transact`'s run limit
// on a node (200 ms unless the chain set another; `transact` arms it
// before it calls `startTransaction`, so it is the limit the three falls run
// under). THE TESTER HOLDS NO RUN TO THE LIMIT UNLESS ITS TEST ASKS
// (`Chain::cut_runs`), and this test does not ask: a pass here is not
// yet a pass under the limit. The time is printed for whoever runs it to
// judge.
//
// WHAT WOULD SHOW IT: `chain.cut_runs(true)` before the two transactions.
// The tester's chain then ends a run at the limit as a node that makes
// blocks does (`transaction timed out`), and the test is on the clock:
// red on a machine slow or busy enough, whatever the service does. Not
// asked for here. One test of the service is on the clock by its own
// choice (tests/network_settings.rs), and none besides.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_first_billed_transaction_after_the_three_longest_falls_is_applied(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    // More than twice the rounds of a fall, in seconds: the tester makes
    // two blocks of it, and the time is spread over both.
    const QUIET_SECONDS: i64 = 500_000;
    let token = setup(&chain);
    fuel_the_setter(&chain, token);
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .net_rates(600, LONGEST_PRICE_HALVING)
        .get()?;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .cpu_rates(600, LONGEST_PRICE_HALVING)
        .get()?;
    set_params(
        &chain,
        DiskParams {
            surge_halving_sec: LONGEST_SURGE_HALVING,
            ..DiskParams::default()
        },
    );

    // THE THREE VALUES AT THE LARGEST THERE IS, written raw.
    fn key_of<T: Table<R>, R: psibase::TableRecord>(id: u8) -> Vec<u8> {
        let mut key = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
        key.push(0);
        key.extend(psio::to_key(&id));
        key
    }
    let price_row = |chain: &Chain, id: u8| {
        chain
            .open::<_, RateLimitPricingTable>()
            .get_index_pk()
            .get(&id)
            .expect("a pricing row")
    };
    chain.finish_block();
    // (CPU is the pricing table's row 0 and bandwidth its row 1)
    for id in [0u8, 1] {
        let mut row = price_row(&chain, id);
        row.avg_usage = 0;
        row.current_usage = 0;
        row.adjuster.activity_count = 0;
        row.adjuster.active_difficulty = u64::MAX;
        chain.kv_put_bytes(
            DbId::Service,
            &key_of::<RateLimitPricingTable, _>(id),
            &psio::to_pssz(&row),
        );
    }
    let mut disk = pricing(&chain);
    disk.surge.taken = 0;
    disk.surge.avg_taken = 0;
    disk.surge.multiplier = u64::MAX;
    disk.surge.adjuster.activity_count = 0;
    disk.surge.adjuster.active_difficulty = u64::MAX;
    chain.kv_put_bytes(
        DbId::Service,
        &key_of::<CapacityPricingTable, _>(2),
        &psio::to_pssz(&disk),
    );
    chain.commit_state();

    // THE QUIET TIME, and the rows as the service keeps them: at the
    // largest, with the rates of the longest halving times.
    chain.start_block_after(MicroSeconds::from_ticks(QUIET_SECONDS * 1_000_000));
    for id in [0u8, 1] {
        let row = price_row(&chain, id);
        assert_eq!(
            (row.adjuster.active_difficulty, row.adjuster.decrease_ppm),
            (u64::MAX, 182),
            "pricing row {id}"
        );
    }
    let kept = surge(&chain);
    assert_eq!(
        (kept.adjuster.active_difficulty, kept.adjuster.decrease_ppm),
        (u64::MAX, 153)
    );

    // THE FIRST BILLED TRANSACTION OF THE BLOCK brings the three up, and
    // the second brings nothing up. Two senders: the same action from one
    // sender twice in a block is the same transaction, and the second is
    // refused as a duplicate before anything is billed.
    let timed = |chain: &Chain, sender: AccountNumber| {
        let started = std::time::Instant::now();
        let trace = push_actions(chain, vec![Wrapper::pack_from(sender).conf_buffer(None)]);
        let took = started.elapsed().as_micros() as u64;
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
        took
    };
    let first = timed(&chain, ALICE);
    let second = timed(&chain, BOB);
    println!(
        "THREE FALLS AT THEIR LONGEST (199,580 + 199,580 + 199,610 rounds, and 3): the first \
         billed transaction of the block took {first} us, the second, which brings nothing \
         up, {second} us"
    );

    // The three are at their floor, in the rows and as a page is told.
    for id in [0u8, 1] {
        assert_eq!(
            price_row(&chain, id).adjuster.active_difficulty,
            1,
            "row {id}"
        );
    }
    assert_eq!(surge(&chain).multiplier, SURGE_FLOOR);
    assert_eq!(prices(&chain), (1, 1, 0));
    Ok(())
}
