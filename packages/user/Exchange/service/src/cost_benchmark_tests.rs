//! What an action costs the chain: CPU (the node's billable time of the
//! transaction), the calls it makes into the token ledger, and the events
//! it leaves in its block (how many, and their bytes). Fixed fixtures and
//! forks; nothing here asserts a time.
//!
//! Scenarios: a market order across 1, 16 and 128 price levels; the worst
//! stop cascade (64 stops, 64 loans, 128 book prices); 100 small trades,
//! which is what a busy block of them carries.
use super::*;
use psibase::InnerTraceEnum;

struct Cost {
    billable_ns: i128,
    inner_actions: u64,
    transfers: u64,
    escrow_reads: u64,
    events: usize,
    event_bytes: usize,
}

fn walk(a: &psibase::ActionTrace, f: &mut impl FnMut(&psibase::ActionTrace)) {
    f(a);
    for inner in &a.inner_traces {
        if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
            walk(child, f);
        }
    }
}

/// A transaction's calls: all of them, the ledger's `transfer`s, its
/// `getEscrow`s, and every call into the ledger whatever it is.
pub fn ledger_calls(trace: &TransactionTrace) -> (u64, u64, u64, u64) {
    let (mut all, mut transfers, mut reads, mut ledger_calls) = (0, 0, 0, 0);
    let ledger = psibase::services::tokens::SERVICE;
    for a in &trace.action_traces {
        walk(a, &mut |t| {
            all += 1;
            if t.action.service == ledger {
                ledger_calls += 1;
                if t.action.method == MethodNumber::from("transfer") {
                    transfers += 1;
                } else if t.action.method == MethodNumber::from("getEscrow") {
                    reads += 1;
                }
            }
        });
    }
    (all, transfers, reads, ledger_calls)
}

/// The exchange's events of the blocks finished since the last call.
fn exchange_events(chain: &Chain) -> (usize, usize) {
    chain.finish_block();
    let events: Vec<_> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == crate::SERVICE)
        .collect();
    (events.len(), events.iter().map(|e| e.event.len()).sum())
}

/// How many times a transaction called each action of each service.
fn call_histogram(trace: &TransactionTrace) -> Value {
    let mut calls: BTreeMap<String, u64> = BTreeMap::new();
    for a in &trace.action_traces {
        walk(a, &mut |t| {
            *calls
                .entry(format!("{}.{}", t.action.service, t.action.method))
                .or_default() += 1;
        });
    }
    json!(calls)
}

fn cost_of(chain: &Chain, trace: &TransactionTrace) -> Cost {
    let (inner_actions, transfers, escrow_reads, _) = ledger_calls(trace);
    let (events, event_bytes) = exchange_events(chain);
    Cost {
        billable_ns: trace
            .action_traces
            .iter()
            .map(|a| a.total_time.ticks() as i128)
            .sum(),
        inner_actions,
        transfers,
        escrow_reads,
        events,
        event_bytes,
    }
}

fn report(scenario: &str, metadata: Value, c: &Cost) {
    println!(
        "EXCHANGE_COST {}",
        json!({"scenario":scenario,"metadata":metadata,
            "billable_ns":c.billable_ns.to_string(),"inner_actions":c.inner_actions,
            "ledger_transfers":c.transfers,"ledger_escrow_reads":c.escrow_reads,
            "events":c.events,"event_bytes":c.event_bytes})
    );
}

/// A book with fine ticks: the relay's price is 10,000 ticks, and `levels`
/// asks rest one tick apart just above it, one lot each.
fn level_fixture(chain: &Chain, f: &Fixture, levels: u64) -> Result<u64, Error> {
    let market = Wrapper::push_from(chain, account!("lp"))
        .create(f.base, f.quote, 1_000_000, 100_000_000, 100, 1)
        .get()?;
    let maker = Wrapper::push_from(chain, account!("alice"));
    for i in 0..levels {
        maker.limit(market, false, 10_001 + i, 100).get()?;
    }
    Ok(market)
}

#[psibase::test_case(packages("Exchange"))]
fn cost_of_a_market_order_across_levels(chain: Chain) -> Result<(), Error> {
    chain.start_block_at("2031-01-01T00:00:00Z".parse().unwrap());
    let f = setup(&chain, true)?;
    for levels in [1_u64, 16, 128] {
        let fixture = chain.fork();
        let market = level_fixture(&fixture, &f, levels)?;
        exchange_events(&fixture);
        let mut expected = None;
        for repeat in 0..9 {
            let sample = fixture.fork();
            let result = Wrapper::push_from(&sample, account!("trader"))
                .trade(market, false, 3_000_000, 0, 256);
            let c = cost_of(&sample, &result.trace);
            let calls = call_histogram(&result.trace);
            let outcome = result.get()?;
            assert_eq!(*expected.get_or_insert(outcome), outcome);
            let crossed = levels
                - sample
                    .open::<_, BookTable>()
                    .get_index_pk()
                    .range((market, false, 0)..=(market, false, u64::MAX))
                    .count() as u64;
            assert!(crossed >= levels.min(120), "{crossed} of {levels} levels");
            // However many levels a route crosses, the ledger moves once
            // in (what the taker spent) and once out (what it received):
            // the makers' proceeds stay in the book until they settle.
            assert_eq!(c.transfers, 2, "one take and one give");
            assert!(
                c.escrow_reads <= 2,
                "each of the book's tokens is checked once"
            );
            if repeat == 0 {
                println!(
                    "EXCHANGE_CALLS {}",
                    json!({"scenario":"market_order_levels","levels":levels,"calls":calls})
                );
            }
            report(
                "market_order_levels",
                json!({"levels":levels,"crossed":crossed,"repeat":repeat,"route_events":outcome.2}),
                &c,
            );
            audit(&sample);
        }
    }
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn cost_of_the_worst_stop_cascade(chain: Chain) -> Result<(), Error> {
    chain.start_block_at("2031-01-01T00:00:00Z".parse().unwrap());
    let f = setup(&chain, true)?;
    Wrapper::push_from(&chain, account!("lender"))
        .lend(f.market, false, 1_000_000)
        .get()?;
    let a = Wrapper::push_from(&chain, account!("alice"));
    let b = Wrapper::push_from(&chain, account!("bob"));
    for price in 1..=64 {
        a.borrow(f.market, true, price, 1).get()?;
    }
    for price in 1..=64 {
        b.limit(f.market, true, price, price * 100).get()?;
    }
    for price in 200..264 {
        b.limit(f.market, false, price, 100).get()?;
    }
    for price in 36..100 {
        a.stop(f.market, true, price, 100).get()?;
    }
    exchange_events(&chain);
    let mut expected = None;
    for repeat in 0..9 {
        let sample = chain.fork();
        let result = Wrapper::push_from(&sample, account!("trader"))
            .trade(f.market, true, 9_000_000, 0, 256);
        let c = cost_of(&sample, &result.trace);
        let outcome = result.get()?;
        assert_eq!(*expected.get_or_insert(outcome), outcome);
        assert_eq!(
            sample
                .open::<_, StopBookTable>()
                .get_index_pk()
                .iter()
                .count(),
            0
        );
        report(
            "worst_stop_cascade",
            json!({"stops":64,"loans":64,"books":128,"repeat":repeat}),
            &c,
        );
        audit(&sample);
    }
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn cost_of_a_hundred_small_trades(chain: Chain) -> Result<(), Error> {
    chain.start_block_at("2031-01-01T00:00:00Z".parse().unwrap());
    let f = setup(&chain, true)?;
    let market = level_fixture(&chain, &f, 3)?;
    exchange_events(&chain);
    for repeat in 0..3 {
        let sample = chain.fork();
        let trader = Wrapper::push_from(&sample, account!("trader"));
        let mut total = Cost {
            billable_ns: 0,
            inner_actions: 0,
            transfers: 0,
            escrow_reads: 0,
            events: 0,
            event_bytes: 0,
        };
        for i in 0..100_u64 {
            // Alternating sides and sizes that differ, so that no two are
            // the same transaction; each moves the relay a little.
            let result = trader.trade(market, i % 2 == 0, 1_000 + i, 0, 16);
            let c = cost_of(&sample, &result.trace);
            result.get()?;
            total.billable_ns += c.billable_ns;
            total.inner_actions += c.inner_actions;
            total.transfers += c.transfers;
            total.escrow_reads += c.escrow_reads;
            total.events += c.events;
            total.event_bytes += c.event_bytes;
        }
        report(
            "hundred_small_trades",
            json!({"trades":100,"repeat":repeat}),
            &total,
        );
        audit(&sample);
    }
    Ok(())
}
