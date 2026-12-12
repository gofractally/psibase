//! The measurements (sections 6 and 7 of the standard, Amendment 6 I6,
//! J3). Run with a filter that starts with `bench` (they do nothing in
//! an ordinary run of the tests):
//!
//!     packages/user/Trade/run-tests.sh bench_
//!
//! Every figure is taken in the chain tester, one action per
//! transaction. For each transaction three times are kept:
//! - `wall`: the test's clock around the tester's `pushTransaction`
//!   (signature-free transaction, the tester's own overhead included);
//! - `tx`: the sum of the transaction's top action traces' `total_time`
//!   (the time inside the transaction's execution, as the tester's trace
//!   reports it: the action, and under it everything it calls);
//! - `trade`: the `total_time` of trade's own action trace alone.

use super::*;
use std::time::Instant;

fn enabled() -> bool {
    let on = std::env::args().any(|a| a.starts_with("bench"));
    if !on {
        println!("(a measurement: run with the filter `bench_`)");
    }
    on
}

/// The time of trade's own action in a trace, in nanoseconds.
fn trade_time(trace: &TransactionTrace) -> (u64, u64) {
    fn find(t: &ActionTrace, out: &mut u64) {
        if t.action.service == TRADE {
            *out += t.total_time.ticks() as u64;
            return;
        }
        for inner in &t.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(a) = &inner.inner {
                find(a, out);
            }
        }
    }
    let mut trade = 0;
    let mut tx = 0;
    for t in &trace.action_traces {
        tx += t.total_time.ticks() as u64;
        find(t, &mut trade);
    }
    (tx, trade)
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_probe(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    w.create(alice, w.tokens[0], w.tokens[1], 1_000_000_000, 100_000_000_000).unwrap();
    for _ in 0..3 {
        let t = Instant::now();
        let r = Wrapper::push_from(&w.chain, bob).take(1, 0, 1000, None, false);
        let wall = t.elapsed();
        println!("BENCH probe wall {wall:?} times {:?} top traces {}", trade_time(&r.trace), r.trace.action_traces.len());
        for t in &r.trace.action_traces {
            println!("BENCH   top {} {} {:?} inner {}", t.action.service, t.action.method, t.total_time, t.inner_traces.len());
        }
    }
    let rows = w.chain.database_rows(DbId::Service);
    let mine: Vec<_> = rows.iter().filter(|(k, _)| k.starts_with(&crate::store::SERVICE_KEY)).collect();
    println!("BENCH rows of trade: {}", mine.len());
    for (k, v) in mine.iter().take(12) {
        println!("BENCH   key {} bytes {:?} value {} bytes, billed {}", k.len(), k, v, psibase::storage_cost(k.len() as u64, *v as u64));
    }
    let t = Instant::now();
    w.chain.start_block();
    println!("BENCH block finish {:?}", t.elapsed());
    Ok(())
}
