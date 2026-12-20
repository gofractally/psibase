//! The candles and the pool points a view asked for (live.md 5): each
//! series is read once, and kept from then on by the events heard.

mod common;
use common::*;
use ex_client_plugin::picture::{Candle, Point};
use ex_client_plugin::wire;

/// The interval the tests read: a minute.
const MINUTE: u32 = 60;

/// Market 1's candles and pool points of a minute as the node's index holds
/// them at a block's end, oldest first.
fn indexed(host: &Host) -> (Vec<Candle>, Vec<Point>) {
    let mut chain = host.chain.clone();
    assert!(
        chain.blocks.last().is_none_or(|b| b.events.is_empty()),
        "the index is read at a block's end"
    );
    let mut candles = wire::candles(
        chain
            .answer(None, &wire::candles_query(1, MINUTE, None))
            .as_bytes(),
    )
    .unwrap();
    let mut points = wire::points(
        chain
            .answer(None, &wire::points_query(1, MINUTE, None))
            .as_bytes(),
    )
    .unwrap();
    candles.sort_by_key(|c| c.start);
    points.sort_by_key(|p| p.start);
    (candles, points)
}

/// The same two series as the plugin holds them, oldest first.
fn held() -> (Vec<Candle>, Vec<Point>) {
    let picture = ex_client_plugin::held();
    let open = &picture.open[&1];
    (
        open.candles[&MINUTE].values().copied().collect(),
        open.points[&MINUTE].values().copied().collect(),
    )
}

/// The two views that hold the series: a chart and the pool's history.
fn views(host: &mut Host) -> [Query; 2] {
    [
        host.open("{ candles(market: 1, interval: 60) { start } }"),
        host.open("{ poolHistory(market: 1, interval: 60) { start } }"),
    ]
}

fn buy(amount: u64) -> Action {
    take(1, 0, amount, 1_000, 1)
}

fn sell(amount: u64) -> Action {
    take(1, 1, amount, 1, 1_000)
}

/// What is heard is folded onto the series held: after every block (buys
/// and sells of the pool, each with its fee in its own token; an entry and
/// an exit, which trade nothing; minutes that start) the candles and the
/// pool points the plugin holds are the index's own, the fee sums of the
/// points with them, and the node was read once a series.
#[test]
fn the_candles_and_the_pool_points_held_are_the_indexs_after_every_block() {
    let mut host = Host::with_market();
    let _views = views(&mut host);
    host.block();
    let reads = host.reads_taken();
    assert_eq!(
        (
            reads.iter().filter(|r| r.contains("candles(")).count(),
            reads.iter().filter(|r| r.contains("poolPoints(")).count()
        ),
        (1, 1),
        "each series is read once: {reads:?}"
    );
    let steps: Vec<(&str, Action, u32)> = vec![
        ("bob", buy(50_000), 1),
        ("bob", sell(80_000), 1),
        ("bob", buy(7_000), 70),
        (
            "carol",
            Action::ExitPool {
                market: 1,
                shares: 1_000,
                at_least: Pair { base: 0, quote: 0 },
            },
            1,
        ),
        ("bob", sell(30_000), 130),
        (
            "carol",
            Action::EnterPool {
                market: 1,
                base: 100_000,
                quote: 200_000,
                at_least: 0,
            },
            1,
        ),
        ("bob", buy(11_000), 1),
        ("bob", sell(9_000), 61),
        ("bob", buy(3_000), 1),
    ];
    for (i, (who, action, seconds)) in steps.into_iter().enumerate() {
        host.act(who, action.clone()).unwrap();
        host.block_after(seconds);
        assert_eq!(held(), indexed(&host), "after step {i}: {action:?}");
    }
    let (candles, points) = held();
    assert!(
        candles.len() >= 3 && points.len() >= 3,
        "minutes started: {} candles, {} points",
        candles.len(),
        points.len()
    );
    assert!(
        points.iter().any(|p| p.fee_base > 0) && points.iter().any(|p| p.fee_quote > 0),
        "a fee was taken in each token: {points:?}"
    );
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "nothing is read again"
    );
}
