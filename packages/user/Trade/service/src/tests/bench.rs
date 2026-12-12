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
        let (wm, wmed, _) = spread(&mut self.wall);
        let (tm, tmed, t99) = spread(&mut self.tx);
        let (am, amed, a99) = spread(&mut self.trade);
        // (Sorted by `spread`.) The tenth percentile is the figure least
        // moved by whatever else the machine is doing.
        let (t10, a10) = (self.tx[n / 10], self.trade[n / 10]);
        let us = |v: u64| v as f64 / 1000.0;
        println!(
            "BENCH book {book:>6} | {name:<26} | n {n:>5} | tx us mean {:>6.1} med {:>6.1} p99 {:>6.1} p10 {:>6.1} | tps {:>5.0} | trade's action us mean {:>5.1} med {:>5.1} p99 {:>6.1} p10 {:>5.1} | wall us mean {:>6.1} med {:>6.1}",
            us(tm), us(tmed), us(t99), us(t10), 1e9 / tm.max(1) as f64, us(am), us(amed), us(a99), us(a10), us(wm), us(wmed)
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

/// The same for an action that may be refused (a claim of an order an
/// earlier claim's collect removed with its page: `no order`): kept only
/// if it was done.
macro_rules! timed_if_done {
    ($stat:expr, $push:expr) => {{
        let t = Instant::now();
        let r = $push;
        let wall = t.elapsed().as_nanos() as u64;
        if r.trace.error.is_none() {
            let (tx, trade) = trade_time(&r.trace);
            $stat.wall.push(wall);
            $stat.tx.push(tx);
            $stat.trade.push(trade);
        }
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
    let alice = w.accounts[0];
    Wrapper::push_from(&w.chain, alice).create(w.tokens[0], w.tokens[1], POOL_X, POOL_Y).get().unwrap();
    // The makers of the book: accounts of their own, 250 orders each (an
    // account has at most 256: Amendment 15).
    let mut makers = Vec::new();
    for i in 0..orders.div_ceil(250).max(2) {
        let maker: AccountNumber = format!("maker{i}").parse().unwrap();
        w.chain.new_account(maker).unwrap();
        for t in w.tokens.clone() {
            let own = Tokens::push_from(&w.chain, maker);
            own.accept(t).get().unwrap();
            own.setState(t, 1).get().unwrap();
            let issuer = Tokens::push_from(&w.chain, w.issuer);
            issuer.mint(t, 1_000_000_000_000u64.into(), memo()).get().unwrap();
            issuer.transfer(t, Address::own(w.issuer), Address::own(maker), 1_000_000_000_000u64.into(), memo(), vec![], 0, 0).get().unwrap();
            w.set_aside(maker, t, 1_000_000_000_000);
            Wrapper::push_from(&w.chain, maker).deposit(t, 1_000_000_000_000).get().unwrap();
        }
        makers.push(maker);
        if i % 20 == 19 {
            w.chain.start_block();
        }
    }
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
                let maker = makers[n / 250];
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
    // The measured actions are put 100 to a block (a block may emit 8,192
    // UI events: about 1,600 takes of the pool, or 200 takes of 16 levels).
    const PER_BLOCK: usize = 100;
    let n = 10_000;

    // What a block's end costs with no trade in it, and with PER_BLOCK takes.
    let mut idle = Vec::new();
    for _ in 0..20 {
        idle.push(finish(&w).0);
    }
    let idle = spread(&mut idle).1;

    // TAKE, THE POOL ALONE: buys and sells of 100,000 base in turn (0.00001% of the pool).
    let mut sides = [Stat::default(), Stat::default()];
    let mut ends = Vec::new();
    let mut events = 0;
    for i in 0..2 * n + 200 {
        let _ = timed!(sides[i % 2], i >= 200, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
        if i % PER_BLOCK == PER_BLOCK - 1 {
            let (took, count) = finish(&w);
            ends.push(took);
            events = count;
        }
    }
    sides[0].report(orders, "take BUY pool alone");
    sides[1].report(orders, "take SELL pool alone");
    println!("BENCH book {orders:>6} | take pool alone: {PER_BLOCK} takes a block, {events} UI events a block ({} a take), block end median {:.1} us (an idle block's: {:.1} us)", events / PER_BLOCK, spread(&mut ends).1 as f64 / 1000.0, idle as f64 / 1000.0);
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
    // (measured: a pool leg up to each level and the level's leg, 2k legs);
    // then the same downward with bids and a sell, which brings the pool
    // back. BUY and SELL are kept apart. 16 levels are 32 legs, the most a
    // take makes: with 20 offered the take is cut by MAX_LEGS at 16.
    for (k, n) in [(1usize, 10_000usize), (4, 5_000), (16, 2_000), (20, 2_000)] {
        let mut stats = [Stat::default(), Stat::default()];
        let mut taken = [0u64; 2];
        for i in 0..n + 20 {
            let side = (i % 2) as u8;
            let (x, y) = pool(&w);
            let mut last = (0, 0);
            let mut made = Vec::new();
            for step in 1..=k as i32 {
                let p = near(x, y, if side == 0 { step + 1 } else { -step - 1 });
                // A bid offers quote: what buys about 10,000 base.
                let amount = if side == 0 { 10_000 } else { crate::math::quote_ceil(10_000, crate::math::Price { m: p.0, x: p.1 }).unwrap() };
                made.push(trade(alice).place(1, side ^ 1, p.0, p.1, amount).get().unwrap());
                last = p;
            }
            finish(&w);
            // More than all of them: the limit (the last level's price) or MAX_LEGS stops it.
            let r = timed!(stats[side as usize], i >= 20, trade(dave).take(1, side, POOL_X / 20, Some(Price { m: last.0, x: last.1 }), false));
            taken[side as usize] = r.get().unwrap().base;
            finish(&w);
            // The maker takes everything back (not measured), so the book does not grow.
            // (The first cancel's minimum collect removes every filled order of the page:
            // the cancels after it find no order.)
            for id in made {
                let _ = trade(alice).cancel(id).get();
            }
        }
        let name = if k == 20 { "20 levels, cut at 32 legs".to_string() } else { format!("{k} levels ({} legs)", 2 * k) };
        stats[0].report(orders, &format!("take BUY {name}"));
        stats[1].report(orders, &format!("take SELL {name}"));
        let _ = taken;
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
            timed_if_done!(closed, trade(*maker).claim(*id));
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
            timed_if_done!(open, trade(*maker).claim(*id));
        }
        finish(&w);
        // The rest is bought and claimed, and the pool is brought back down.
        trade(dave).take(1, 0, 1_000_000, Some(Price { m: p.0, x: p.1 }), false).get().unwrap();
        for (maker, id) in &ids {
            let _ = trade(*maker).claim(*id).get();
        }
        let (x2, _) = pool(&w);
        if x2 < x {
            trade(dave).take(1, 1, x - x2, None, false).get().unwrap();
        }
        finish(&w);
    }
    // (Amendment 15: a claim collects its order's whole page, here 50 orders of one level.)
    open.report(orders, "claim (page of 50 paid)");
    closed.report(orders, "claim (page of 50 removed)");

}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_10_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        throughput(10, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_1000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        throughput(1_000, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_throughput_book_100000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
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

/// What each action writes, on a small state: rows, bytes, what storage
/// bills, the UI events, and the index request.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_rows_and_events(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let (base, quote) = (w.tokens[0], w.tokens[1]);
    w.create(carol, base, quote, 1_000_000_000, 100_000_000_000).unwrap();
    w.events();
    macro_rules! see {
        ($name:expr, $act:expr) => {{
            let before = rows_of_trade(&w.chain);
            let out = $act;
            let after = rows_of_trade(&w.chain);
            let events = w.events();
            let bytes: usize = w.model.events.iter().map(|e| match e.split(' ').next().unwrap() {
                "traded" => 42, "activity" => 58, "marketCreated" => 13, "poolChanged" => 45, "levelChanged" => 54, "balanceChanged" => 21, "orderChanged" => 70, _ => 21,
            }).sum();
            println!("BENCH rows | {:<34} | {} | UI events {} ({} bytes of data)", $name, row_change(&before, &after), events.len(), bytes);
            out
        }};
    }
    w.set_aside(alice, base, 1000);
    see!("deposit (a token held already)", { w.stamp(); Wrapper::push_from(&w.chain, alice).deposit(base, 1000).get().unwrap(); w.model.deposit(alice.value, base, 1000).unwrap() });
    see!("withdraw", w.withdraw(alice, base, 1000).unwrap());
    see!("create", w.create(alice, base, quote, 1_000_000, 100_000_000).unwrap());
    see!("join", w.join(bob, 1, 1_000_000).unwrap());
    see!("leave (part)", w.leave(bob, 1, 400_000).unwrap());
    see!("leave (all: the share row goes)", w.leave(bob, 1, 600_000).unwrap());
    let p = near(1_000_000_000, 100_000_000_000, 2);
    let a = see!("place (opens a level)", w.place(alice, 1, 1, p, 300_000_000).unwrap());
    let b = see!("place (joins a level)", w.place(bob, 1, 1, p, 300_000_000).unwrap());
    see!("take pool alone (buy)", w.take(carol, 1, 0, 1_000, None, false).unwrap());
    see!("take pool alone (sell)", w.take(carol, 1, 1, 1_000, None, false).unwrap());
    see!("take: pool leg + part of a level", w.take(carol, 1, 0, 2_100_000, Some(p), false).unwrap());
    see!("claim (order stays)", w.claim(alice, a).unwrap());
    see!("cancel (order of an open level)", w.cancel(bob, b).unwrap());
    see!("take: buys the level out", w.take(carol, 1, 0, 400_000_000, Some(p), false).unwrap());
    see!("claim (closed level, last order)", w.claim(alice, a).unwrap());
    let q = near(1_000_000_000, 100_000_000_000, -6);
    see!("take with rest (no leg, rests a bid)", w.take(carol, 1, 0, 50_000, Some(q), true).unwrap());
    println!("BENCH rows | (a row that is rewritten with the same size shows as no change of bytes: the market row in every take, join and leave; the level row in a fill; the order row in a claim; the counter row in a place)");
    println!("BENCH rows | index request: no key; value 57 bytes (70 for a take that traded); gas stated {} ({} for a take that traded)", crate::index::GAS, crate::index::GAS_TRADED);
    Ok(())
}

/// The time and the size of every query of section 4, at pages of 10
/// and of 100, as pql and as GraphQL text, against a book.
fn queries(orders: usize, chain: Chain) {
    let mut w = book(chain, orders);
    let [alice, _bob, carol, _dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let issuer = w.issuer;
    // 120 markets (alice's, with a share in each), 110 tokens on the issuer's balance, 300 trades, carol's history.
    for _ in 0..119 {
        Wrapper::push_from(&w.chain, alice).create(w.tokens[0], w.tokens[1], 1_000_000, 100_000_000).get().unwrap();
    }
    let t = Tokens::push_from(&w.chain, issuer);
    for _ in 0..110 {
        let id = t.create(Precision::new(4).unwrap(), u64::MAX.into()).get().unwrap();
        t.mint(id, 1_000_000u64.into(), memo()).get().unwrap();
        w.set_aside(issuer, id, 1_000);
        Wrapper::push_from(&w.chain, issuer).deposit(id, 1_000).get().unwrap();
    }
    for i in 0..300 {
        Wrapper::push_from(&w.chain, carol).take(1, (i % 2) as u8, 100_000, None, false).get().unwrap();
        if i % 100 == 99 {
            w.chain.start_block();
        }
    }
    w.chain.start_block();
    w.chain.start_block();
    let users = [("alice", w.login(alice)), ("carol", w.login(carol)), ("mint", w.chain.login(issuer, TRADE).unwrap())];
    let login = |name: &str| users.iter().find(|(n, _)| *n == name).map(|(_, l)| l.clone()).unwrap_or_default();
    let list = |root: &str, call: &str, fields: &str, size: usize| {
        let args = if call.contains('(') { format!("{}, first: {size})", call.trim_end_matches(')')) } else { format!("{call}(first: {size})") };
        format!("query {{ {root} {{ {args} {{ edges {{ cursor node {{ {fields} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}")
    };
    let mut cases: Vec<(String, String, String)> = Vec::new(); // name, who, query
    cases.push(("market(id)".into(), "".into(), "query { public { market(id: 1) { id base quote poolBase poolQuote shares feeBase feeQuote } } }".into()));
    for size in [10, 100] {
        cases.push((format!("markets x{size}"), "".into(), list("public", "markets", "id base quote poolBase poolQuote shares feeBase feeQuote", size)));
        cases.push((format!("levels x{size}"), "".into(), list("public", "levels(market: 1, side: 1)", "m x generation remaining shares acc", size)));
        cases.push((format!("trades x{size}"), "".into(), list("public", "trades(market: 1)", "market side base quote fee poolBase legs", size)));
        cases.push((format!("balances x{size}"), "mint".into(), list("me(user: \"mint\")", "balances", "token amount", size)));
        cases.push((format!("orders x{size}"), "alice".into(), list("me(user: \"alice\")", "orders(market: 1)", "id market side m x generation shares acc0 taken remaining claimable open", size)));
        cases.push((format!("poolShares x{size}"), "alice".into(), list("me(user: \"alice\")", "poolShares", "market shares", size)));
        cases.push((format!("history x{size}"), "carol".into(), list("me(user: \"carol\")", "history(market: 1)", "account market kind token amount base quote fee order", size)));
    }
    let handlers = psibase::schema_handlers();
    for (name, who, q) in cases {
        let login = login(&who);
        // The compiled query, caught on its way to the door; the JSON the client writes of the answer.
        let body = std::cell::RefCell::new(Vec::new());
        let json = psio::graphql::Client::plain_json()
            .graphql::<String>(&q, &psio::graphql::Variables::new(), Some(&handlers), |post| {
                if let psio::graphql::Post::Query(b) = &post {
                    *body.borrow_mut() = b.to_vec();
                }
                door(&w.chain, &login, post)
            })
            .unwrap();
        let rows = json.matches("\"cursor\"").count();
        let body = body.into_inner();
        let (mut pql, mut text) = (Vec::new(), Vec::new());
        let (mut pql_bytes, mut text_bytes) = (0, 0);
        for i in 0..220 {
            let t = Instant::now();
            let reply = w.chain.post_auth(TRADE, "/pql", HttpBody { contentType: "application/octet-stream".into(), body: body.clone().into() }, &login).unwrap();
            let took = t.elapsed().as_nanos() as u64;
            assert_eq!(reply.status, 200);
            pql_bytes = reply.body.len();
            let t = Instant::now();
            let reply = w.chain.post_auth(TRADE, "/graphql", HttpBody::graphql(&q), &login).unwrap();
            let took_text = t.elapsed().as_nanos() as u64;
            assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
            text_bytes = reply.body.len();
            if i >= 20 {
                pql.push(took);
                text.push(took_text);
            }
        }
        let (pm, pmed, p99) = spread(&mut pql);
        let (tm, tmed, t99) = spread(&mut text);
        let us = |v: u64| v as f64 / 1000.0;
        println!(
            "BENCH query book {orders:>6} | {name:<15} | rows {rows:>3} | pql us mean {:>7.1} med {:>7.1} p99 {:>7.1}, request {} bytes, answer {pql_bytes} bytes | GraphQL text us mean {:>7.1} med {:>7.1} p99 {:>7.1}, answer {text_bytes} bytes",
            us(pm), us(pmed), us(p99), body.len(), us(tm), us(tmed), us(t99)
        );
    }
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_queries_book_10_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        queries(10, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_queries_book_1000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        queries(1_000, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_queries_book_100000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        queries(100_000, chain);
    }
    Ok(())
}

/// A short measurement for tuning: the take path only, on a book of 1,000.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_quick(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 1_000);
    let [alice, _bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let mut sides = [Stat::default(), Stat::default()];
    for i in 0..6200 {
        let _ = timed!(sides[i % 2], i >= 200, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
        if i % 100 == 99 {
            finish(&w);
        }
    }
    sides[0].report(1000, "take BUY pool alone");
    sides[1].report(1000, "take SELL pool alone");
    for (k, n) in [(1usize, 1_500usize), (4, 800), (16, 400)] {
        let mut stats = [Stat::default(), Stat::default()];
        for i in 0..n + 20 {
            let side = (i % 2) as u8;
            let (x, y) = pool(&w);
            let mut last = (0, 0);
            let mut made = Vec::new();
            for step in 1..=k as i32 {
                let p = near(x, y, if side == 0 { step + 1 } else { -step - 1 });
                let amount = if side == 0 { 10_000 } else { crate::math::quote_ceil(10_000, crate::math::Price { m: p.0, x: p.1 }).unwrap() };
                made.push(trade(alice).place(1, side ^ 1, p.0, p.1, amount).get().unwrap());
                last = p;
            }
            finish(&w);
            let _ = timed!(stats[side as usize], i >= 20, trade(dave).take(1, side, POOL_X / 20, Some(Price { m: last.0, x: last.1 }), false));
            finish(&w);
            // (The first cancel's minimum collect removes every filled order of the page:
            // the cancels after it find no order.)
            for id in made {
                let _ = trade(alice).cancel(id).get();
            }
        }
        stats[0].report(1000, &format!("take BUY {k} levels"));
        stats[1].report(1000, &format!("take SELL {k} levels"));
    }
    let mut place = Stat::default();
    let mut cancel = Stat::default();
    let mut ids = Vec::new();
    for i in 0..2000u64 {
        let p = near(POOL_X, POOL_Y, 40 + (i % 50) as i32);
        ids.push(timed!(place, trade(carol).place(1, 1, p.0, p.1, 50_000)).get().unwrap());
        if i % 100 == 99 {
            finish(&w);
        }
    }
    for (i, id) in ids.into_iter().enumerate() {
        let _ = timed!(cancel, trade(carol).cancel(id));
        if i % 100 == 99 {
            finish(&w);
        }
    }
    place.report(1000, "place (joins a level)");
    cancel.report(1000, "cancel");
    Ok(())
}

/// What the arithmetic alone costs, run in the tester's engine with no
/// host call: the pool leg's search, and the rest of a leg's numbers.
#[test]
fn bench_math() {
    if !enabled() {
        return;
    }
    use crate::math::*;
    let (x, y) = (POOL_X, POOL_Y);
    let p = { let p = near(x, y, 2); Price { m: p.0, x: p.1 } };
    let mut best = [u64::MAX; 3];
    for _ in 0..7 {
        let t = Instant::now();
        let mut sum = 0u64;
        for i in 0..20_000u64 {
            sum = sum.wrapping_add(buy_pool_leg(x - i, y + i, x / 20, Some(p)));
        }
        best[0] = best[0].min(t.elapsed().as_nanos() as u64 / 20_000);
        let t = Instant::now();
        for i in 0..20_000u64 {
            sum = sum.wrapping_add(sell_pool_leg(x + (x / 500) - i, y - (y / 500) + i, x / 20, Some(p)));
        }
        best[1] = best[1].min(t.elapsed().as_nanos() as u64 / 20_000);
        let t = Instant::now();
        for i in 0..20_000u64 {
            let q = quote_ceil(10_000 + i, p).unwrap();
            sum = sum.wrapping_add(fee(q)).wrapping_add(acc_step(q, 300_000 + i as u128) as u64).wrapping_add(earned(150_000, 1u128 << 70, i as u128).unwrap()).wrapping_add(remaining(150_000, 1_000_000 + i, 3_000_000));
        }
        best[2] = best[2].min(t.elapsed().as_nanos() as u64 / 20_000);
        assert!(sum != 1);
    }
    println!("BENCH math | pool leg search, bounded: buy {} ns, sell {} ns | a level leg's numbers (price, fee, acc, earned, remaining): {} ns", best[0], best[1], best[2]);
}

/// Whether the index service's events fit the gas their requests state
/// (`TRADE_INDEX_GAS` at build time sets another figure, to find how
/// much an event uses): an activity alone, and a take that traded.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_index_gas(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    w.create(alice, w.tokens[0], w.tokens[1], 1_000_000_000, 100_000_000_000).unwrap();
    for i in 0..5 {
        w.take(bob, 1, i % 2, 1_000, None, false).unwrap();
    }
    w.chain.start_block();
    w.chain.start_block();
    let login = w.login(bob);
    let v = ask_as(&w.chain, &login, "query { public { trades(market: 1) { nodes { base } } } me(user: \"bob\") { history(market: 1) { nodes { kind } } deposits: history(market: 0) { nodes { kind } } } }");
    println!(
        "BENCH index gas {} / {}: of 5 takes that traded, {} are in trades and {} in history; of bob's 2 deposits, {} are in history",
        crate::index::GAS,
        crate::index::GAS_TRADED,
        v["data"]["public"]["trades"]["nodes"].as_array().unwrap().len(),
        v["data"]["me"]["history"]["nodes"].as_array().unwrap().len(),
        v["data"]["me"]["deposits"]["nodes"].as_array().unwrap().len()
    );
    Ok(())
}

/// A MIXED STREAM on a book: takes of the pool, places, cancels, takes
/// through a level.
fn mixed(orders: usize, chain: Chain) {
    let w = book(chain, orders);
    let [alice, _bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    const PER_BLOCK: usize = 100;
    let n = 10_000;
    let mut rng = Rng(7 + orders as u64);
    let levels = if orders <= 10 { 5 } else if orders <= 1000 { 50 } else { 100 };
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
            // (Where the pool has come to stand, a price of the book may cross: another kind then.)
            let r = trade(dave).place(1, side, p.0, p.1, amount);
            if r.trace.error.is_some() {
                continue;
            }
            let (tx, own) = trade_time(&r.trace);
            stat.tx.push(tx);
            stat.trade.push(own);
            stat.wall.push(tx);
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
fn bench_mixed_book_10_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        mixed(10, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_mixed_book_1000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        mixed(1_000, chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_mixed_book_100000_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if enabled() {
        mixed(100_000, chain);
    }
    Ok(())
}

/// THE INDEX SERVICE'S TIME (J3): its work is done when a block is
/// finished. Blocks of 1,000 actions against blocks with none; and the
/// same 1,000 pushes timed, for what the request costs the chain thread
/// is inside the action's own time.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_index_service(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 1_000);
    let carol = w.accounts[2];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let mut idle = Vec::new();
    for _ in 0..30 {
        idle.push(finish(&w).0);
    }
    let (_, idle_med, _) = spread(&mut idle);
    let idle_low = idle[idle.len() / 10];
    let (mut takes, mut places) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        for i in 0..1000 {
            trade(carol).take(1, (i % 2) as u8, 100_000, None, false).get().unwrap();
        }
        takes.push(finish(&w).0);
        let mut ids = Vec::new();
        for i in 0..1000u64 {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            ids.push(trade(carol).place(1, 1, p.0, p.1, 50_000).get().unwrap());
        }
        places.push(finish(&w).0);
        for id in ids {
            trade(carol).cancel(id).get().unwrap();
        }
        finish(&w);
    }
    let (_, take_med, _) = spread(&mut takes);
    let (_, place_med, _) = spread(&mut places);
    let us = |v: u64| v as f64 / 1000.0;
    println!(
        "BENCH index service | block end: idle median {:.0} us (tenth percentile {:.0}); with 1,000 takes that traded (2,000 rows) median {:.0} us, lowest {:.0}; with 1,000 places (1,000 rows) median {:.0} us, lowest {:.0} | per index request: a take {:.2} us, an activity {:.2} us (medians less the idle median)",
        us(idle_med), us(idle_low), us(take_med), us(takes[0]), us(place_med), us(places[0]),
        take_med.saturating_sub(idle_med) as f64 / 1e6, place_med.saturating_sub(idle_med) as f64 / 1e6
    );
    Ok(())
}

/// THE GAS OF A TAKE'S INDEX EVENT WITH THE CANDLES (Amendment 11): whether
/// every event fits the gas its request states (`TRADE_INDEX_GAS` at build
/// time states another figure for all requests). The cases: a take alone
/// in its block, days apart (six NEW candle rows; the first: the
/// market's first trade); takes alone in their blocks a second apart and
/// eight in one block (folds, with new highs and lows); small and large
/// amounts. An event that runs out of gas leaves no row at all, so the
/// take is then missing from `trades`.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_candle_gas(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let mut w = World::new(chain, 2, 2, 1 << 62);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    for t in [t0, t1] {
        w.deposit(alice, t, 1 << 61).unwrap();
        w.deposit(bob, t, 1 << 61).unwrap();
    }
    w.create(alice, t0, t1, 1 << 60, 1 << 60).unwrap();
    w.events();
    let mut takes = 0;
    // Alone in its block, days apart: six new rows each (the first: no NEWEST row yet).
    for i in 0..10u64 {
        w.block_at_next(86400, 86399);
        w.take(bob, 1, (i % 2) as u8, if i < 5 { 1_000 + i } else { (1 << 57) + i }, None, false).unwrap();
        takes += 1;
    }
    // Alone in its block, a second apart, and then eight in one block: folds.
    w.block_at_next(86400, 5);
    for i in 0..12u64 {
        w.take(bob, 1, (i % 2) as u8, (1 << 56) + (i * 7919) % 1000, None, false).unwrap();
        takes += 1;
    }
    w.chain.set_auto_block_start(false);
    for i in 0..8u64 {
        w.take(bob, 1, ((i / 2) % 2) as u8, (1 << 55) + i, None, false).unwrap();
        takes += 1;
    }
    w.chain.set_auto_block_start(true);
    w.chain.start_block();
    w.chain.start_block();
    let v = answer(&w.chain, None, "query { public { trades(market: 1) { nodes { base } } e: candles(market: 1, interval: 5) { nodes { trades } } f: candles(market: 1, interval: 15) { nodes { trades } } a: candles(market: 1, interval: 60) { nodes { trades } } b: candles(market: 1, interval: 300) { nodes { trades } } c: candles(market: 1, interval: 3600) { nodes { trades } } d: candles(market: 1, interval: 86400) { nodes { trades } } } }");
    let in_trades = v["public"]["trades"]["nodes"].as_array().unwrap().len();
    let in_candles: Vec<u64> = ["e", "f", "a", "b", "c", "d"].iter().map(|k| v["public"][k]["nodes"].as_array().unwrap().iter().map(|n| n["trades"].as_u64().unwrap()).sum()).collect();
    let fits = in_trades == takes && in_candles.iter().all(|n| *n == takes as u64);
    if !fits {
        // Which are there (newest first), by their base: the first ten are 1,000.. and 2^57.., the next twelve 2^56.., the eight of one block 2^55..
        println!("BENCH candle gas: the base of the takes in trades: {:?}", v["public"]["trades"]["nodes"].as_array().unwrap().iter().map(|n| n["base"].as_u64().unwrap()).collect::<Vec<_>>());
    }
    println!("BENCH candle gas {}: of {takes} takes that traded, {in_trades} are in trades; in the candles of each interval {in_candles:?}: {}", crate::index::GAS_TRADED, if fits { "FITS" } else { "TOO LITTLE" });
    Ok(())
}

/// THE HOT PATH (Amendment 15, P10 (a)): place, take of the pool and
/// withdraw by an account that has `n` open orders and funds enough in its
/// stored balance; and the cancel of the order just placed. The same test
/// runs on the build before pages and after.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_hot(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 1_000);
    let carol = w.accounts[2];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let mut have = 0usize;
    for n in [0usize, 1, 31, 32, 255, 256] {
        while have < n {
            let p = near(POOL_X, POOL_Y, 300 + (have % 100) as i32);
            trade(carol).place(1, 1, p.0, p.1, 50_000 + have as u64).get().unwrap();
            have += 1;
            if have % 50 == 0 {
                finish(&w);
            }
        }
        finish(&w);
        let mut sides = [Stat::default(), Stat::default()];
        for i in 0..2200 {
            let _ = timed!(sides[i % 2], i >= 200, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
            if i % 100 == 99 {
                finish(&w);
            }
        }
        sides[0].report(n, "HOT take BUY pool alone");
        sides[1].report(n, "HOT take SELL pool alone");
        let mut out = Stat::default();
        for i in 0..1100 {
            let _ = timed!(out, i >= 100, trade(carol).withdraw(w.tokens[0], 1));
            if i % 100 == 99 {
                finish(&w);
            }
        }
        out.report(n, "HOT withdraw");
        if n < 256 {
            let (mut place, mut cancel) = (Stat::default(), Stat::default());
            for i in 0..1100u64 {
                let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
                let id = timed!(place, i >= 100, trade(carol).place(1, 1, p.0, p.1, 50_000)).get().unwrap();
                let _ = timed!(cancel, i >= 100, trade(carol).cancel(id));
                if i % 50 == 49 {
                    finish(&w);
                }
            }
            place.report(n, "HOT place (joins a level)");
            cancel.report(n, "HOT cancel (the newest)");
        }
    }
    println!("BENCH (the first column of the HOT lines is the account's open orders, not the book's)");
    Ok(())
}

// ---------------------------------------------------------------------
// AMENDMENT 15: the measurements of P10 and M6.

/// The rows of an account's pages: (255 for its row of turn and counts
/// or the page's number, key bytes, value bytes).
fn page_rows(w: &World, a: AccountNumber) -> Vec<(u8, usize, usize)> {
    let mut prefix = crate::store::SERVICE_KEY.to_vec();
    prefix.push(crate::store::PAGE);
    prefix.extend(a.value.to_be_bytes());
    w.chain.database_rows(DbId::Service).into_iter().filter(|(k, _)| k.starts_with(&prefix)).map(|(k, size)| (if k.len() == prefix.len() { 255 } else { k[prefix.len()] }, k.len(), size)).collect()
}

fn counted(rows: &[(u8, usize, usize)]) -> u64 {
    rows.iter().map(|r| psibase::storage_cost(r.1 as u64, r.2 as u64)).sum()
}

/// How many `orderChanged` trade sent since the events were last taken.
fn orders_told(w: &World) -> usize {
    w.chain.take_events().iter().filter(|e| e.service == TRADE).filter(|e| event_text(e).starts_with("orderChanged")).count()
}

/// The account's stored balance of a token and what all its orders
/// would pay in the market-2 quote if collected (asks: what they can claim).
fn stored_and_owed(w: &World, a: AccountNumber, token: u32) -> (u64, u64) {
    let login = w.chain.login(a, TRADE).unwrap();
    let mut owed = 0;
    let mut after = String::new();
    let mut stored = 0;
    loop {
        let v = ask_as(&w.chain, &login, &format!("query {{ me(user: \"{a}\") {{ balances {{ nodes {{ token amount }} }} orders(market: 0{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ claimable }} }} }} }}"))["data"].clone();
        stored = v["me"]["balances"]["nodes"].as_array().unwrap().iter().find(|n| n["token"] == json!(token)).map_or(0, |n| n["amount"].as_u64().unwrap());
        let list = &v["me"]["orders"];
        owed += list["nodes"].as_array().unwrap().iter().map(|n| n["claimable"].as_u64().unwrap()).sum::<u64>();
        if list["pageInfo"]["hasNextPage"] != json!(true) {
            return (stored, owed);
        }
        after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
    }
}

/// M6 AND P10. One maker (carol) with `n` asks; `paying`: all of them on
/// ONE level of a second market, which another account buys a little of
/// before every measured action, so that every order of the page the
/// action collects is paid; otherwise on levels of the first market far
/// from the pool, `spread` of them on a level of its own (a page of 32
/// then asks for 32 level rows) or all on one.
fn pages_case(chain: Chain, n: usize, paying: bool, spread: bool) {
    let w = book(chain, 1_000);
    let [alice, _bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    // The second market, on the same pair, and its pool brought to the level.
    trade(alice).create(w.tokens[0], w.tokens[1], POOL_X, POOL_Y).get().unwrap();
    let near2 = near(POOL_X, POOL_Y, 2);
    let level = Price { m: near2.0, x: near2.1 };
    let name = format!("{n:>3} orders, {}", if paying { "ALL PAYING" } else if spread { "nothing to pay, a level each" } else { "nothing to pay, one level" });
    // (The pool of the second market is brought to the level's price before the level has orders.)
    trade(dave).take(2, 0, POOL_X / 20, Some(level), false).get().unwrap();
    for i in 0..n {
        if paying {
            trade(carol).place(2, 1, level.m, level.x, 500_000_000).get().unwrap();
        } else {
            let p = near(POOL_X, POOL_Y, 300 + if spread { (i % 100) as i32 } else { 0 });
            trade(carol).place(1, 1, p.0, p.1, 50_000 + i as u64).get().unwrap();
        }
        if i % 50 == 49 {
            finish(&w);
        }
    }
    finish(&w);
    let rows = page_rows(&w, carol);
    let of_pages: Vec<(u8, usize, usize)> = rows.iter().copied().filter(|r| r.0 != 255).collect();
    println!("BENCH pages | {name} | rows (page, or 255 for the account's row with its balances; key; value) {rows:?} | the pages counted {} ({} an order)", counted(&of_pages), counted(&of_pages) / n.max(1) as u64);
    // Before every measured action: every order of the maker earns something.
    let feed = || {
        if paying {
            trade(dave).take(2, 0, 20_000, Some(level), false).get().unwrap();
        }
    };
    let mut told = Vec::new();
    let mut sides = [Stat::default(), Stat::default()];
    for i in 0..700 {
        feed();
        w.chain.take_events();
        let _ = timed!(sides[i % 2], i >= 100, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
        told.push(orders_told(&w));
        if i % 50 == 49 {
            finish(&w);
        }
    }
    sides[0].report(n, &format!("PAGES take BUY pool | {name}"));
    sides[1].report(n, &format!("PAGES take SELL pool | {name}"));
    let mut out = Stat::default();
    for i in 0..400 {
        feed();
        let _ = timed!(out, i >= 50, trade(carol).withdraw(w.tokens[0], 1));
        if i % 50 == 49 {
            finish(&w);
        }
    }
    out.report(n, &format!("PAGES withdraw | {name}"));
    if n < 256 {
        let (mut place, mut cancel) = (Stat::default(), Stat::default());
        for i in 0..400u64 {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            feed();
            let id = timed!(place, i >= 50, trade(carol).place(1, 1, p.0, p.1, 50_000)).get().unwrap();
            feed();
            let _ = timed!(cancel, i >= 50, trade(carol).cancel(id));
            if i % 25 == 24 {
                finish(&w);
            }
        }
        place.report(n, &format!("PAGES place | {name}"));
        cancel.report(n, &format!("PAGES cancel (the newest) | {name}"));
    } else {
        // At the cap: the cancel of an old order and the place that takes its room.
        let (mut place, mut cancel) = (Stat::default(), Stat::default());
        let all = answer(&w.chain, Some(carol), "query { me(user: \"carol\") { orders(market: 0, first: 100) { nodes { id page } } } }");
        let mut id = all["me"]["orders"]["nodes"][40]["id"].as_u64().unwrap();
        for i in 0..400u64 {
            feed();
            let _ = timed!(cancel, i >= 50, trade(carol).cancel(id));
            feed();
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            id = timed!(place, i >= 50, trade(carol).place(1, 1, p.0, p.1, 50_000)).get().unwrap();
            if i % 25 == 24 {
                finish(&w);
            }
        }
        place.report(n, &format!("PAGES place (the 256th) | {name}"));
        cancel.report(n, &format!("PAGES cancel (in page 1) | {name}"));
    }
    told.sort();
    println!("BENCH pages | {name} | `orderChanged` of a take's collect: median {} (least {}, most {})", told[told.len() / 2], told[0], told[told.len() - 1]);
}

macro_rules! pages_bench {
    ($name:ident, $n:expr, $paying:expr, $spread:expr) => {
        #[psibase::test_case(packages("Tokens", "Trade"))]
        fn $name(chain: psibase::Chain) -> Result<(), psibase::Error> {
            if enabled() {
                pages_case(chain, $n, $paying, $spread);
            }
            Ok(())
        }
    };
}
pages_bench!(bench_pages_000, 0, false, true);
pages_bench!(bench_pages_001_quiet, 1, false, true);
pages_bench!(bench_pages_032_quiet, 32, false, true);
pages_bench!(bench_pages_032_quiet_one_level, 32, false, false);
pages_bench!(bench_pages_256_quiet, 256, false, true);
pages_bench!(bench_pages_256_quiet_one_level, 256, false, false);
pages_bench!(bench_pages_001_paying, 1, true, false);
pages_bench!(bench_pages_032_paying, 32, true, false);
pages_bench!(bench_pages_256_paying, 256, true, false);

/// P10: a shortage that the LAST page in the turn's order covers (eight
/// pages collected: seven with nothing to pay, a level each order, and
/// one with all 32 paying), and one that needs ALL of 256 paying orders;
/// `cancelAll(0)` of 32 and of 256.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_pages_full(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 1_000);
    let [alice, bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let quote = w.tokens[1];
    trade(alice).create(w.tokens[0], w.tokens[1], POOL_X, POOL_Y).get().unwrap();
    let near2 = near(POOL_X, POOL_Y, 2);
    let level = Price { m: near2.0, x: near2.1 };
    trade(dave).take(2, 0, POOL_X / 20, Some(level), false).get().unwrap();

    // CAROL: pages 0 to 6 in market 1, a level each order of a page; page 7 on the level of market 2.
    for i in 0..256usize {
        if i < 224 {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            trade(carol).place(1, 1, p.0, p.1, 50_000 + i as u64).get().unwrap();
        } else {
            trade(carol).place(2, 1, level.m, level.x, 50_000_000).get().unwrap();
        }
    }
    // BOB: 256 orders on the level (he has none before: his book orders are alice's and bob's... so a third maker is used below).
    let _ = bob;
    finish(&w);
    // The turn is brought to page 0: the action that collects page 7 says so by its events.
    let mut at_zero = false;
    for _ in 0..9 {
        trade(dave).take(2, 0, 1_000_000, Some(level), false).get().unwrap();
        w.chain.take_events();
        trade(carol).withdraw(w.tokens[0], 1).get().unwrap();
        if orders_told(&w) == 32 {
            at_zero = true;
            break;
        }
    }
    assert!(at_zero);
    let mut last = Stat::default();
    let mut told = Vec::new();
    for i in 0..120 {
        trade(dave).take(2, 0, 1_000_000, Some(level), false).get().unwrap();
        let (stored, owed) = stored_and_owed(&w, carol, quote);
        w.chain.take_events();
        // Everything stored and owed: the eight pages, the last one paying; the turn is at 0 again.
        let _ = timed!(last, i >= 20, trade(carol).withdraw(quote, stored + owed));
        told.push(orders_told(&w));
        finish(&w);
    }
    last.report(256, "PAGES withdraw, 8 pages collected, the last paying");
    println!("BENCH pages | of those: `orderChanged` {:?}", (told.iter().min(), told.iter().max()));

    // ERIN is not in this world: carol's orders are cancelled (measured) and placed anew, all on the level.
    let mut all = Stat::default();
    for round in 0..8 {
        let before = rows_of_trade(&w.chain);
        w.chain.take_events();
        let r = timed!(all, trade(carol).cancelAll(0));
        let _ = r;
        let events = w.chain.take_events().iter().filter(|e| e.service == TRADE).count();
        if round == 0 {
            println!("BENCH pages | cancelAll(0) of 256 (224 on 100 levels, 32 on one): {} | UI events {events}", row_change(&before, &rows_of_trade(&w.chain)));
        }
        finish(&w);
        for i in 0..256usize {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            trade(carol).place(1, 1, p.0, p.1, 50_000 + i as u64).get().unwrap();
            if i % 50 == 49 {
                finish(&w);
            }
        }
        finish(&w);
    }
    all.report(256, "PAGES cancelAll(0) of 256, 100 levels");
    trade(carol).cancelAll(0).get().unwrap();
    finish(&w);
    let mut all = Stat::default();
    for round in 0..40 {
        for i in 0..32usize {
            let p = near(POOL_X, POOL_Y, 300 + (i % 100) as i32);
            trade(carol).place(1, 1, p.0, p.1, 50_000 + i as u64).get().unwrap();
        }
        finish(&w);
        let before = rows_of_trade(&w.chain);
        w.chain.take_events();
        let _ = timed!(all, round >= 5, trade(carol).cancelAll(0));
        if round == 0 {
            let events = w.chain.take_events().iter().filter(|e| e.service == TRADE).count();
            println!("BENCH pages | cancelAll(0) of 32 on 32 levels: {} | UI events {events}", row_change(&before, &rows_of_trade(&w.chain)));
        }
        finish(&w);
    }
    all.report(32, "PAGES cancelAll(0) of 32, 32 levels");

    // ALL 256 PAYING, and a withdrawal of everything: eight pages, 256 orders paid.
    for i in 0..256usize {
        trade(carol).place(2, 1, level.m, level.x, 50_000_000).get().unwrap();
        if i % 50 == 49 {
            finish(&w);
        }
    }
    finish(&w);
    let mut full = Stat::default();
    let mut told = Vec::new();
    for i in 0..60 {
        trade(dave).take(2, 0, 1_000_000, Some(level), false).get().unwrap();
        let (stored, owed) = stored_and_owed(&w, carol, quote);
        w.chain.take_events();
        let before = rows_of_trade(&w.chain);
        let _ = timed!(full, i >= 10, trade(carol).withdraw(quote, stored + owed));
        if i == 0 {
            println!("BENCH pages | a withdrawal that collects 8 pages, all 256 paying: {}", row_change(&before, &rows_of_trade(&w.chain)));
        }
        told.push(orders_told(&w));
        finish(&w);
    }
    full.report(256, "PAGES withdraw, 8 pages collected, all 256 paying");
    println!("BENCH pages | of those: `orderChanged` {:?}", (told.iter().min(), told.iter().max()));
    Ok(())
}

/// What storage counts for a page of 1, 5, 16 and 32 orders: orders just
/// placed on levels nothing has filled, and orders on a level that has
/// been filled and that have been paid (`acc0` and `taken` not 0).
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_pages_storage(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 1_000);
    let [_alice, _bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let near2 = near(POOL_X, POOL_Y, 2);
    let level = Price { m: near2.0, x: near2.1 };
    // (The pool is brought to the level's price before the level has orders.)
    trade(dave).take(1, 0, POOL_X / 20, Some(level), false).get().unwrap();
    for filled in [false, true] {
        let mut have = 0;
        for n in [1usize, 5, 16, 32, 33, 64, 256] {
            while have < n {
                if filled {
                    // A fill before each order joins, so `acc0` is not 0; one after, and a claim, so `taken` is not 0.
                    trade(carol).place(1, 1, level.m, level.x, 50_000_000 + have as u64).get().unwrap();
                    trade(dave).take(1, 0, 20_000, Some(level), false).get().unwrap();
                } else {
                    let p = near(POOL_X, POOL_Y, 300 + (have % 100) as i32);
                    trade(carol).place(1, 1, p.0, p.1, 50_000 + have as u64 * 1_000).get().unwrap();
                }
                have += 1;
            }
            if filled {
                for _ in 0..8 {
                    trade(carol).withdraw(w.tokens[0], 1).get().unwrap();
                }
            }
            finish(&w);
            let rows: Vec<(u8, usize, usize)> = page_rows(&w, carol).into_iter().filter(|r| r.0 != 255).collect();
            let c = counted(&rows);
            let bytes: usize = rows.iter().map(|r| r.1 + r.2).sum();
            println!("BENCH pages storage | {} | {n:>3} orders | rows {} | key + value bytes {bytes} ({:.1} an order) | counted {c} ({:.1} an order)", if filled { "filled and paid" } else { "just placed   " }, rows.len(), bytes as f64 / n as f64, c as f64 / n as f64);
        }
        trade(carol).cancelAll(0).get().unwrap();
        finish(&w);
    }
    Ok(())
}

/// The take of the pool by an account that has no order, alone (for
/// comparing builds back to back).
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bench_take0(chain: psibase::Chain) -> Result<(), psibase::Error> {
    if !enabled() {
        return Ok(());
    }
    let w = book(chain, 10);
    let carol = w.accounts[2];
    let trade = |a: AccountNumber| Wrapper::push_from(&w.chain, a);
    let mut sides = [Stat::default(), Stat::default()];
    for i in 0..6400 {
        let _ = timed!(sides[i % 2], i >= 400, trade(carol).take(1, (i % 2) as u8, 100_000, None, false));
        if i % 100 == 99 {
            finish(&w);
        }
    }
    sides[0].report(0, "TAKE0 BUY pool alone");
    sides[1].report(0, "TAKE0 SELL pool alone");
    Ok(())
}
