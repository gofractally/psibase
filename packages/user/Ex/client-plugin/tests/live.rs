//! The exchange's plugin over a mock node: what a view asks is answered
//! from the picture, and the picture is kept by the service's events.

mod common;
use common::*;
use serde_json::json;

const MARKET: &str = "{ market(id: 1) { id feePpm base { id precision } quote { id precision } pool { base quote shares } last { m x } } stamp { block } }";

#[test]
fn a_market_is_answered_from_the_picture_and_follows_the_pool_by_events_alone() {
    let mut host = Host::with_market();
    let query = host.open(MARKET);
    let first = host.latest(&query);
    assert_eq!(first["market"]["pool"], json!({ "base": 10_000_000, "quote": 20_000_000, "shares": first["market"]["pool"]["shares"] }));
    assert_eq!(first["market"]["base"], json!({ "id": 1, "precision": 4 }));
    assert!(host.followed(&query), "live: the answer's own `followed`");
    // ONE subscription for the market; nothing else read of the node for it.
    assert_eq!(host.subscribed_taken().iter().filter(|t| t.contains("market(id: 1)")).count(), 1);
    host.reads_taken();

    host.act("bob", take(1, 0, 1000, 3, 1)).unwrap();
    host.block();
    let after = host.latest(&query);
    let pool = &host.chain.model.markets[&1];
    assert_eq!(after["market"]["pool"]["base"], json!(pool.x));
    assert_eq!(after["market"]["pool"]["quote"], json!(pool.y));
    assert!(pool.x < 10_000_000);
    assert_eq!(host.reads_taken(), Vec::<String>::new(), "the events alone: nothing is read again");
    assert!(host.subscribed_taken().is_empty());
}

/// Lists 13, 14: a printed price is made text in ONE function, which rounds
/// to 9 significant digits. The model's two cases: a pool leg toward a
/// limit stops one step short of it, and a decimal that is no binary
/// fraction is a hair under itself.
#[test]
fn a_printed_price_is_rounded_to_nine_digits_never_cut() {
    use ex_client_plugin::preview::px_text;
    use ex_model::math::Px;
    let pair = |p: Px| (p.m, p.x);
    let short = Px::floor(10_025, 100).unwrap();
    assert_eq!(px_text((short.m - 1, short.x), 4, 4), "100.25");
    assert_eq!(px_text(pair(Px::floor(105, 100).unwrap()), 4, 4), "1.05");
    // The tokens' places move the point: 2 quote atoms per base atom, four places against two, is 200.
    assert_eq!(px_text(pair(Px::floor(2, 1).unwrap()), 4, 2), "200");
    assert_eq!(px_text(pair(Px::floor(2, 1).unwrap()), 2, 4), "0.02");
    // Nine digits, half up; small and large.
    assert_eq!(px_text(pair(Px::floor(1_234_567_894, 1_000_000_000).unwrap()), 0, 0), "1.23456789");
    assert_eq!(px_text(pair(Px::floor(1_234_567_896, 1_000_000_000).unwrap()), 0, 0), "1.2345679");
    assert_eq!(px_text(pair(Px::floor(1, 3_000_000).unwrap()), 0, 0), "0.000000333333333");
    assert_eq!(px_text(pair(Px::floor(123_456_789_012, 1).unwrap()), 0, 0), "123456789000");
    assert_eq!(px_text(pair(Px::floor(999_999_999_9, 1).unwrap()), 0, 1), "1000000000");
}
