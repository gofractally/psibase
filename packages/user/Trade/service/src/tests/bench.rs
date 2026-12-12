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


/// The times of one kind of action.
#[derive(Default)]
struct Stat {
    wall: Vec<u64>,
    tx: Vec<u64>,
    trade: Vec<u64>,
}

fn spread(v: &mut Vec<u64>) -> (u64, u64, u64) {
    if v.is_empty() {
        return (0, 0, 0);
    }
    v.sort();
    (v.iter().sum::<u64>() / v.len() as u64, v[v.len() / 2], v[(v.len() * 99) / 100])
}

impl Stat {
    fn report(&mut self, book: usize, name: &str) {
        let n = self.tx.len();
        let (wm, wmed, w99) = spread(&mut self.wall);
        let (tm, tmed, t99) = spread(&mut self.tx);
        let (am, amed, a99) = spread(&mut self.trade);
        let us = |v: u64| v as f64 / 1000.0;
        println!(
            "BENCH book {book:>6} | {name:<22} | n {n:>5} | tx us mean {:>7.1} med {:>7.1} p99 {:>7.1} | tps {:>6.0} | trade's action us mean {:>6.1} med {:>6.1} p99 {:>6.1} | wall us mean {:>7.1} med {:>7.1} p99 {:>7.1}",
            us(tm), us(tmed), us(t99), 1e9 / tm.max(1) as f64, us(am), us(amed), us(a99), us(wm), us(wmed), us(w99)
        );
    }
}

/// Runs one transaction and keeps its three times; it must succeed.
/// With `keep` false (warming up) the times are dropped.
macro_rules! timed {
    ($stat:expr, $push:expr) => {
        timed!($stat, true, $push)
    };
    ($stat:expr, $keep:expr, $push:expr) => {{
        let t = Instant::now();
        let r = $push;
        let wall = t.elapsed().as_nanos() as u64;
        if let Some(e) = r.trace.error.as_ref() {
            panic!("a measured action was refused: {e}");
        }
        if $keep {
            let (tx, trade) = trade_time(&r.trace);
            $stat.wall.push(wall);
            $stat.tx.push(tx);
            $stat.trade.push(trade);
        }
        r
    }};
}

/// What an action wrote to trade's rows: (rows written or removed, the
/// change of key + value bytes, the change of what storage bills).
fn rows_of_trade(chain: &Chain) -> std::collections::BTreeMap<Vec<u8>, usize> {
    chain.database_rows(DbId::Service).into_iter().filter(|(k, _)| k.starts_with(&crate::store::SERVICE_KEY)).collect()
}

fn row_change(before: &std::collections::BTreeMap<Vec<u8>, usize>, after: &std::collections::BTreeMap<Vec<u8>, usize>) -> String {
    let (mut put, mut removed, mut bytes, mut billed) = (0, 0, 0i64, 0i64);
    let mut written = 0u64;
    for (k, v) in after {
        // (A row rewritten with the same size is not seen here; the notes say which are.)
        if before.get(k) != Some(v) {
            put += 1;
            written += (k.len() + v) as u64;
        }
    }
    for k in before.keys() {
        if !after.contains_key(k) {
            removed += 1;
        }
    }
    for (map, sign) in [(after, 1i64), (before, -1i64)] {
        for (k, v) in map {
            bytes += sign * (k.len() + v) as i64;
            billed += sign * psibase::storage_cost(k.len() as u64, *v as u64) as i64;
        }
    }
    format!("rows new or resized {put}, removed {removed}, bytes written {written}, net bytes {bytes:+}, net billed {billed:+}")
}

const POOL_X: u64 = 1_000_000_000_000;
const POOL_Y: u64 = 100_000_000_000_000;
const RICH: u64 = 1 << 60;

/// A chain with one market and a book of `orders` open orders, half bids
/// and half asks, on levels 20 grid steps and more from the pool (out of
/// the way of the measured takes), by two makers.
fn book(chain: Chain, orders: usize) -> World {
    let mut w = World::new(chain, 2, 4, RICH);
    for a in w.accounts.clone() {
        for t in w.tokens.clone() {
            w.set_aside(a, t, RICH / 2);
            Wrapper::push_from(&w.chain, a).deposit(t, RICH / 2).get().unwrap();
        }
    }
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    Wrapper::push_from(&w.chain, alice).create(w.tokens[0], w.tokens[1], POOL_X, POOL_Y).get().unwrap();
    let levels = match orders {
        0..=10 => 5,
        11..=1000 => 50,
        _ => 100,
    };
    let per_level = orders / (2 * levels);
    let t = Instant::now();
    let mut n = 0;
    for i in 0..per_level {
        for l in 0..levels {
            for side in 0..2u8 {
                let p = near(POOL_X, POOL_Y, if side == 0 { -40 - l as i32 } else { 40 + l as i32 });
                let maker = if (i + l) % 2 == 0 { alice } else { bob };
                Wrapper::push_from(&w.chain, maker).place(1, side, p.0, p.1, 100_000 + (i as u64 % 7) * 1000).get().unwrap();
                n += 1;
                if n % 200 == 0 {
                    w.chain.start_block();
                }
            }
        }
    }
    w.chain.start_block();
    w.chain.take_events();
    println!("BENCH book {orders:>6} | built: {n} orders on {} levels in {:?}", 2 * levels, t.elapsed());
    w
}

/// The pool's reserves now, read from the service's row.
fn pool(w: &World) -> (u64, u64) {
    let v = answer(&w.chain, None, "query { public { market(id: 1) { poolBase poolQuote } } }");
    (v["public"]["market"]["poolBase"].as_u64().unwrap(), v["public"]["market"]["poolQuote"].as_u64().unwrap())
}

/// Finishes the block and returns how long that took (the index
/// service's work of the block is done there) and how many UI events
/// the block had.
fn finish(w: &World) -> (u64, usize) {
    let t = Instant::now();
    w.chain.start_block();
    let took = t.elapsed().as_nanos() as u64;
    (took, w.chain.take_events().iter().filter(|e| e.service == TRADE).count())
}

fn throughput(orders: usize, chain: Chain) {
    let w = book(chain, orders);
    let [alice, bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    const PER_BLOCK: usize = 100;
    let n = 10_000;

    // What a block's end costs with no trade in it, and with PER_BLOCK takes.
    let mut idle = Vec::new();
    for _ in 0..20 {
        idle.push(finish(&w).0);
    }
    let idle = spread(&mut idle).1;

    // TAKE, THE POOL ALONE: buys and sells of 100,000 base in turn (0.00001% of the pool).
    let mut stat = Stat::default();
    let mut ends = Vec::new();
    let mut events = 0;
    for i in 0..n + 200 {
        let _ = timed!(stat, i >= 200, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
        if i % PER_BLOCK == PER_BLOCK - 1 {
            let (took, count) = finish(&w);
            ends.push(took);
            events = count;
        }
    }
    stat.report(orders, "take pool only");
    println!("BENCH book {orders:>6} | take pool only: {PER_BLOCK} takes a block, {events} UI events a block ({} a take), block end median {:.1} us (an idle block's: {:.1} us)", events / PER_BLOCK, spread(&mut ends).1 as f64 / 1000.0, idle as f64 / 1000.0);
    // THE INDEX SERVICE'S WORK is done when the block is finished: blocks
    // of 1,000 takes (1,000 index requests, each two rows) against blocks
    // with no transaction.
    let mut full = Vec::new();
    for _ in 0..8 {
        for i in 0..1000 {
            trade(carol).take(1, (i % 2) as u8, 100_000, None, false).get().unwrap();
        }
        full.push(finish(&w).0);
    }
    let full = spread(&mut full).1;
    println!("BENCH book {orders:>6} | INDEX SERVICE: a block of 1,000 takes ends in {:.1} us, an idle block in {:.1} us: {:.2} us an index request (a take: two rows written)", full as f64 / 1000.0, idle as f64 / 1000.0, full.saturating_sub(idle) as f64 / 1e6);
    let mut full = Vec::new();
    for _ in 0..8 {
        let mut ids = Vec::new();
        for i in 0..1000u64 {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            ids.push(trade(carol).place(1, 1, p.0, p.1, 50_000).get().unwrap());
        }
        full.push(finish(&w).0);
        for id in ids {
            trade(carol).cancel(id).get().unwrap();
        }
        finish(&w);
    }
    let full = spread(&mut full).1;
    println!("BENCH book {orders:>6} | INDEX SERVICE: a block of 1,000 places ends in {:.1} us: {:.2} us an index request (an activity: one row written)", full as f64 / 1000.0, full.saturating_sub(idle) as f64 / 1e6);

    // TAKE THROUGH k LEVELS: k asks of 10,000 on the k grid prices above
    // the pool (placed, not measured), one buy through all of them
    // (measured: k pool legs and k level legs); then the same downward
    // with bids and a sell, which brings the pool back.
    for (k, n) in [(1usize, 10_000usize), (4, 5_000), (16, 2_000)] {
        let mut stat = Stat::default();
        let mut legs = 0u64;
        for i in 0..n + 20 {
            let side = (i % 2) as u8;
            let (x, y) = pool(&w);
            let mut total = 0u64;
            let mut last = (0, 0);
            let mut made = Vec::new();
            for step in 1..=k as i32 {
                let p = near(x, y, if side == 0 { step + 1 } else { -step - 1 });
                // A bid offers quote: what buys about 10,000 base.
                let amount = if side == 0 { 10_000 } else { crate::math::quote_ceil(10_000, crate::math::Price { m: p.0, x: p.1 }).unwrap() };
                made.push(trade(alice).place(1, side ^ 1, p.0, p.1, amount).get().unwrap());
                total += 10_000;
                last = p;
            }
            let _ = finish(&w);
            // Enough to pass the last level; the limit stops it there.
            let r = timed!(stat, i >= 20, trade(dave).take(1, side, total + POOL_X / 20, Some(Price { m: last.0, x: last.1 }), false));
            legs = legs.max(r.get().unwrap().base);
            finish(&w);
            // The makers take their proceeds (not measured), so the book does not grow.
            for id in made {
                let _ = trade(alice).claim(id).get();
            }
        }
        let _ = legs;
        stat.report(orders, &format!("take through {k} levels"));
    }

    // PLACE: orders joining the levels of the book; CANCEL: the same orders.
    let mut stat = Stat::default();
    let mut placed = Vec::new();
    let mut rng = Rng(7 + orders as u64);
    let levels = if orders <= 10 { 5 } else if orders <= 1000 { 50 } else { 100 };
    for i in 0..n + 200 {
        let side = rng.below(2) as u8;
        let l = rng.below(levels) as i32;
        let p = near(POOL_X, POOL_Y, if side == 0 { -40 - l } else { 40 + l });
        let maker = if i % 2 == 0 { carol } else { dave };
        let amount = 50_000 + rng.below(50_000);
        let r = timed!(stat, i >= 200, trade(maker).place(1, side, p.0, p.1, amount));
        placed.push((maker, r.get().unwrap()));
        if i % PER_BLOCK == PER_BLOCK - 1 {
            finish(&w);
        }
    }
    stat.report(orders, "place (joins a level)");
    let mut stat = Stat::default();
    for (i, (maker, id)) in placed.iter().enumerate() {
        let _ = timed!(stat, i >= 200, trade(*maker).cancel(*id));
        if i % PER_BLOCK == PER_BLOCK - 1 {
            finish(&w);
        }
    }
    stat.report(orders, "cancel");
    // PLACE on a price that has no level yet, and the cancel that empties it.
    let mut place = Stat::default();
    let mut cancel = Stat::default();
    for i in 0..2_000 {
        let p = near(POOL_X, POOL_Y, 300 + (i % 500) as i32);
        let r = timed!(place, trade(carol).place(1, 1, p.0, p.1, 50_000));
        let id = r.get().unwrap();
        let _ = timed!(cancel, trade(carol).cancel(id));
        if i % 50 == 49 {
            finish(&w);
        }
    }
    place.report(orders, "place (opens a level)");
    cancel.report(orders, "cancel (empties level)");

    // CLAIM: 100 orders of 100 makers' worth on one ask level just above
    // the pool, one buy that fills part of it, then each order claims
    // (measured); the level is then bought out and the orders claim again
    // (measured apart: that claim removes the order).
    let mut open = Stat::default();
    let mut closed = Stat::default();
    for round in 0..50 {
        let (x, y) = pool(&w);
        let p = near(x, y, 2);
        let mut ids = Vec::new();
        for i in 0..100 {
            let maker = if i % 2 == 0 { alice } else { bob };
            ids.push((maker, trade(maker).place(1, 1, p.0, p.1, 20_000).get().unwrap()));
        }
        finish(&w);
        trade(dave).take(1, 0, POOL_X / 20, Some(Price { m: p.0, x: p.1 }), false).get().unwrap();
        // (The buy stopped at the level's price having bought it out or not: buy part of it first.)
        let _ = round;
        for (maker, id) in &ids {
            let _ = timed!(closed, trade(*maker).claim(*id));
        }
        finish(&w);
        // Part of a level: half of it, the pool being at its price already.
        let mut ids = Vec::new();
        for i in 0..100 {
            let maker = if i % 2 == 0 { alice } else { bob };
            ids.push((maker, trade(maker).place(1, 1, p.0, p.1, 20_000).get().unwrap()));
        }
        finish(&w);
        trade(dave).take(1, 0, 1_000_000, Some(Price { m: p.0, x: p.1 }), false).get().unwrap();
        for (maker, id) in &ids {
            let _ = timed!(open, trade(*maker).claim(*id));
        }
        finish(&w);
        // The rest is bought and claimed, and the pool is brought back down.
        trade(dave).take(1, 0, 1_000_000, Some(Price { m: p.0, x: p.1 }), false).get().unwrap();
        for (maker, id) in &ids {
            trade(*maker).claim(*id).get().unwrap();
        }
        let (x2, _) = pool(&w);
        if x2 < x {
            trade(dave).take(1, 1, x - x2, None, false).get().unwrap();
        }
        finish(&w);
    }
    open.report(orders, "claim (order stays)");
    closed.report(orders, "claim (closed, removes)");

    // A MIXED STREAM: 45% takes of the pool (a buy, a sell), 25% places on
    // the book's levels, 20% cancels of those, 10% takes through one level.
    let mut stat = Stat::default();
    let mut mine: Vec<u64> = Vec::new();
    let mut done = 0;
    let mut i = 0;
    while done < n {
        i += 1;
        let roll = rng.below(100);
        if roll < 45 {
            let amount = 50_000 + rng.below(100_000);
            let _ = timed!(stat, trade(carol).take(1, (i % 2) as u8, amount, None, false));
        } else if roll < 70 || mine.is_empty() {
            let side = rng.below(2) as u8;
            let l = rng.below(levels) as i32;
            let p = near(POOL_X, POOL_Y, if side == 0 { -40 - l } else { 40 + l });
            let amount = 50_000 + rng.below(50_000);
            let r = timed!(stat, trade(dave).place(1, side, p.0, p.1, amount));
            mine.push(r.get().unwrap());
        } else if roll < 90 {
            let id = mine.swap_remove(rng.below(mine.len() as u64) as usize);
            let _ = timed!(stat, trade(dave).cancel(id));
        } else {
            let side = rng.below(2) as u8;
            let (x, y) = pool(&w);
            let p = near(x, y, if side == 0 { 2 } else { -2 });
            let amount = if side == 0 { 10_000 } else { crate::math::quote_ceil(10_000, crate::math::Price { m: p.0, x: p.1 }).unwrap() };
            // (The pool may stand where this price would cross: then this round is another kind.)
            let Ok(id) = trade(alice).place(1, side ^ 1, p.0, p.1, amount).get() else { continue };
            let _ = timed!(stat, trade(carol).take(1, side, POOL_X / 20, Some(Price { m: p.0, x: p.1 }), false));
            let _ = trade(alice).claim(id).get();
        }
        done += 1;
        if done % PER_BLOCK == 0 {
            finish(&w);
        }
    }
    stat.report(orders, "mixed stream");
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_10(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        throughput(10, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_1000(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        throughput(1_000, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_100000(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        throughput(100_000, chain);
    }
    Ok(())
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
        fn show(t: &ActionTrace, depth: usize) {
            println!("BENCH   {}{} {} {} ns", "  ".repeat(depth), t.action.service, t.action.method, t.total_time.ticks());
            for inner in &t.inner_traces {
                if let psibase::InnerTraceEnum::ActionTrace(a) = &inner.inner {
                    show(a, depth + 1);
                }
            }
        }
        for t in &r.trace.action_traces {
            show(t, 0);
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
