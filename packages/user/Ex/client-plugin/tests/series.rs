//! The candles and the pool points a view asked for (live.md 5): each
//! series is read once, and kept from then on by the events heard.
//!
//! A SERIES IS JOINED AT ITS ANSWER'S OWN BLOCK. A read goes its own way to
//! the node, beside the socket the events come by, so an answer and the
//! events of the blocks around it cross: the answer holds everything up to
//! its block, and exactly the events of LATER blocks are folded onto it,
//! each once, whichever came first. The tests play the three ways they can
//! cross, and hold the candles, the pool points' closes and their fee sums
//! to the index's own after each.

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

/// The market's own view: it keeps market 1 open whatever the series' views do.
fn market_view(host: &mut Host) -> Query {
    host.open("{ market(id: 1) { id pool { base quote } last { m x } } }")
}

/// A minute with trades of both sides in it, heard and indexed: what a
/// series' answer holds before the test's own blocks.
fn traded_before(host: &mut Host) {
    host.act("bob", buy(20_000)).unwrap();
    host.act("bob", sell(15_000)).unwrap();
    host.block();
}

/// The candles of both series' reads, and nothing else, are out.
fn only_the_series_were_read(host: &mut Host) {
    let reads = host.reads_taken();
    assert_eq!(
        (
            reads.len(),
            reads.iter().filter(|r| r.contains("candles(")).count(),
            reads.iter().filter(|r| r.contains("poolPoints(")).count()
        ),
        (2, 1, 1),
        "the two series are read, once each: {reads:?}"
    );
}

/// Nothing is kept for a read once none is out.
fn nothing_is_kept() {
    let picture = ex_client_plugin::held();
    let open = &picture.open[&1];
    assert_eq!(
        (open.reads_out, open.heard.len()),
        (0, 0),
        "no series read is out, and nothing heard is kept"
    );
}

/// The candles, then the points' closes, then the points' fee sums, each
/// held to the index's own (three lines, so a failure says which).
fn the_series_are_the_indexs(host: &Host, when: &str) {
    let ((candles, points), (indexed_candles, indexed_points)) = (held(), indexed(host));
    assert_eq!(candles, indexed_candles, "{when}: the candles");
    let close = |p: &Point| (p.start, p.base, p.quote, p.shares);
    assert_eq!(
        points.iter().map(close).collect::<Vec<_>>(),
        indexed_points.iter().map(close).collect::<Vec<_>>(),
        "{when}: the pool points' closes"
    );
    let fees = |p: &Point| (p.start, p.fee_base, p.fee_quote);
    assert_eq!(
        points.iter().map(fees).collect::<Vec<_>>(),
        indexed_points.iter().map(fees).collect::<Vec<_>>(),
        "{when}: the pool points' fee sums"
    );
}

/// (a) THE ANSWER IS OF AN EARLIER BLOCK THAN WHAT WAS HEARD WHILE IT WAS ON
/// ITS WAY. The node answered the two reads at once and its answers are
/// late; two blocks (trades of both sides, a pool change, the second block
/// in the next minute) are heard first. The answers replace the series, and
/// what was heard of those two later blocks is in them once: the trades in
/// the candles, the pool as it is now in the open point's close, the fees in
/// the points' sums.
#[test]
fn what_is_heard_of_a_later_block_before_a_series_answer_is_in_the_series_once() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    host.reads_taken();
    host.hold = vec!["read"];
    let _views = views(&mut host);
    only_the_series_were_read(&mut host);
    assert_eq!(host.held_out(), 2, "both answers are on their way");
    host.act("bob", buy(7_000)).unwrap();
    host.act("bob", sell(9_000)).unwrap();
    host.block_after(70);
    host.act(
        "carol",
        Action::ExitPool {
            market: 1,
            shares: 1_000,
            at_least: Pair { base: 0, quote: 0 },
        },
    )
    .unwrap();
    host.act("bob", sell(4_000)).unwrap();
    host.act("bob", buy(6_000)).unwrap();
    host.block();
    assert_eq!(
        ex_client_plugin::held().open[&1].candles.get(&MINUTE),
        None,
        "no series is held before its answer"
    );
    host.answer_held();
    the_series_are_the_indexs(&host, "after the late answers");
    let (candles, points) = held();
    assert_eq!(
        (candles.len(), points.len()),
        (2, 2),
        "the minute of the answer and the minute heard since"
    );
    nothing_is_kept();
    // And it goes on by events, each once.
    host.act("bob", buy(5_000)).unwrap();
    host.block();
    the_series_are_the_indexs(&host, "a block later");
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "nothing is read again"
    );
}

/// (b) THE ANSWER IS OF A LATER BLOCK THAN THE EVENTS HEARD SO FAR. Two
/// blocks are finished at the node, and the reads are answered as of the
/// second, before the socket's word of either arrives. The answers hold
/// both blocks' trades and the pool as the second left it; when the events
/// of the first arrive, and then of the second, none is folded onto the
/// series again: not into the candles, not into the fee sums, and the open
/// point's close does not go back to the pool of the first. The block after
/// them is folded as ever.
#[test]
fn what_is_heard_of_a_block_the_answer_holds_after_it_is_not_counted_again() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    host.reads_taken();
    host.subscribed_taken();
    host.hold_events = true;
    host.act("bob", buy(7_000)).unwrap();
    host.act("bob", sell(9_000)).unwrap();
    host.block();
    host.act("bob", sell(40_000)).unwrap();
    host.block();
    let _views = views(&mut host);
    only_the_series_were_read(&mut host);
    assert_eq!(
        host.subscribed_taken(),
        Vec::<String>::new(),
        "the market was open already: its subscription is the one it had"
    );
    the_series_are_the_indexs(&host, "as answered, no event of the two blocks heard yet");
    host.send_held_block();
    the_series_are_the_indexs(
        &host,
        "after the events of the first block the answer holds",
    );
    host.send_held_block();
    the_series_are_the_indexs(&host, "after the events of the answer's own block");
    host.act("bob", sell(3_000)).unwrap();
    host.block();
    the_series_are_the_indexs(&host, "a block later");
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "nothing is read again"
    );
}

/// (b, the other way round) THE ANSWER IS OF THE BLOCK THAT WAS HEARD WHILE
/// THE READ WAS ON ITS WAY. The reads are slow to reach the node; a block is
/// heard meanwhile, and is kept for them; they are answered as of that very
/// block. What was kept is of a block the answer holds: none of it is
/// folded onto the series.
#[test]
fn what_was_heard_while_a_read_was_out_of_a_block_its_answer_holds_is_not_counted_again() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    host.reads_taken();
    host.slow_reads = true;
    let _views = views(&mut host);
    only_the_series_were_read(&mut host);
    host.act("bob", buy(7_000)).unwrap();
    host.act("bob", sell(9_000)).unwrap();
    host.block();
    assert_eq!(
        ex_client_plugin::held().open[&1].heard.len(),
        4,
        "the block's two pool changes and two trades are kept for the reads that are out"
    );
    host.reads_arrive();
    the_series_are_the_indexs(&host, "answered as of the block heard meanwhile");
    nothing_is_kept();
    host.act("bob", buy(2_000)).unwrap();
    host.block();
    the_series_are_the_indexs(&host, "a block later");
}

/// A SERIES ASKED FOR IN THE BLOCK ITS TRADE IS IN: the answer is of the
/// block before (the index has no open block), and the block's events,
/// which come at its end, are of a later block than the answer: folded once.
#[test]
fn a_series_asked_for_while_a_block_is_open_gets_that_blocks_trades_by_its_events() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    host.act("bob", buy(7_000)).unwrap();
    let _views = views(&mut host);
    host.act("bob", sell(9_000)).unwrap();
    host.block();
    the_series_are_the_indexs(&host, "at the block's end");
}

/// WHAT IS KEPT FOR A SERIES READ IS KEPT ONLY WHILE ONE IS OUT, however the
/// read ends. A view that lets go of its query while the read is out (the
/// task is dropped where it waits), and a read that fails: after either,
/// a block is heard and none of it is kept.
#[test]
fn nothing_heard_is_kept_once_no_series_read_is_out() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    // Let go of while the answers are on their way.
    host.hold = vec!["read"];
    let views_out = views(&mut host);
    host.act("bob", buy(7_000)).unwrap();
    host.block();
    let picture = ex_client_plugin::held();
    assert_eq!(
        (picture.open[&1].reads_out, picture.open[&1].heard.len()),
        (2, 2),
        "two reads are out; the block's pool change and trade are kept for them"
    );
    for view in views_out {
        host.close(view);
    }
    nothing_is_kept();
    host.act("bob", sell(9_000)).unwrap();
    host.block();
    nothing_is_kept();
    host.answer_held();
    nothing_is_kept();
    // A read the node does not answer.
    host.fail_reads = true;
    let _failed = views(&mut host);
    host.act("bob", buy(3_000)).unwrap();
    host.block();
    nothing_is_kept();
}

/// A SERIES READ ASKED OF A MARKET THAT WAS ANSWERED AGAIN MEANWHILE IS NOT
/// TAKEN. The subscription ends while the read's answer is on its way;
/// blocks pass that nobody hears; the person presses Refresh and the market
/// is answered anew. The late answer is of the old market's time and the
/// new one heard nothing for it: it is dropped, the series is read again
/// (the views still want it), and what is held is the index's own.
#[test]
fn a_series_answer_for_a_market_answered_again_meanwhile_is_not_taken() {
    let mut host = Host::with_market();
    let _market = market_view(&mut host);
    traded_before(&mut host);
    host.reads_taken();
    host.hold = vec!["read"];
    let _views = views(&mut host);
    only_the_series_were_read(&mut host);
    // (Only these two answers are late: what is read from here on is answered at once.)
    host.hold.clear();
    host.end_subscriptions("lost");
    host.act("bob", buy(7_000)).unwrap();
    host.block_after(70);
    host.act("bob", sell(9_000)).unwrap();
    host.block();
    assert_eq!(
        host.view("refresh", psio::to_pssz(&()))
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    host.answer_held();
    let reads = host.reads_taken();
    assert!(
        reads.iter().filter(|r| r.contains("candles(")).count() == 1
            && reads.iter().filter(|r| r.contains("poolPoints(")).count() == 1,
        "each series is read again, once, for the market as it was answered anew: {reads:?}"
    );
    the_series_are_the_indexs(&host, "after the market was answered again");
    nothing_is_kept();
    host.act("bob", buy(2_000)).unwrap();
    host.block();
    the_series_are_the_indexs(&host, "a block later");
}
