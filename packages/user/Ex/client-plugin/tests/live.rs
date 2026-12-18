//! The exchange's plugin over a mock node: what a view asks is answered
//! from the picture, and the picture is kept by the service's events.

mod common;
use common::*;
use serde_json::json;

const MARKET: &str = "{ market(id: 1) { id feePpm base { id precision } quote { id precision } pool { base quote shares } last { quote base } } stamp { block live } }";

#[test]
fn a_market_is_answered_from_the_picture_and_follows_the_pool_by_events_alone() {
    let mut host = Host::with_market();
    let query = host.open(MARKET);
    let first = host.latest(&query);
    assert_eq!(first["market"]["pool"], json!({ "base": 10_000_000, "quote": 20_000_000, "shares": first["market"]["pool"]["shares"] }));
    assert_eq!(first["market"]["base"], json!({ "id": 1, "precision": 4 }));
    assert_eq!(first["stamp"]["live"], json!(true));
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
