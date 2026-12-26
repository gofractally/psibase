//! The exchange's plugin over a mock node: what a view asks is answered
//! from the picture, and the picture is kept by the service's events.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput};
use serde_json::json;

const MARKET: &str = "{ market(id: 1) { id feePpm base { id precision } quote { id precision } pool { base quote shares } last { m x } } stamp { block } }";

#[test]
fn a_market_is_answered_from_the_picture_and_follows_the_pool_by_events_alone() {
    let mut host = Host::with_market();
    let query = host.open(MARKET);
    let first = host.latest(&query);
    assert_eq!(
        first["market"]["pool"],
        json!({ "base": 10_000_000, "quote": 20_000_000, "shares": first["market"]["pool"]["shares"] })
    );
    assert_eq!(first["market"]["base"], json!({ "id": 1, "precision": 4 }));
    assert!(host.followed(&query), "live: the answer's own `followed`");
    // ONE subscription for the market; nothing else read of the node for it.
    assert_eq!(
        host.subscribed_taken()
            .iter()
            .filter(|t| t.contains("market(id: 1)"))
            .count(),
        1
    );
    host.reads_taken();

    host.act("bob", take(1, 0, 1000, 3, 1)).unwrap();
    host.block();
    let after = host.latest(&query);
    let pool = &host.chain.model.markets[&1];
    assert_eq!(after["market"]["pool"]["base"], json!(pool.x));
    assert_eq!(after["market"]["pool"]["quote"], json!(pool.y));
    assert!(pool.x < 10_000_000);
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "the events alone: nothing is read again"
    );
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
    assert_eq!(
        px_text(pair(Px::floor(1_234_567_894, 1_000_000_000).unwrap()), 0, 0),
        "1.23456789"
    );
    assert_eq!(
        px_text(pair(Px::floor(1_234_567_896, 1_000_000_000).unwrap()), 0, 0),
        "1.2345679"
    );
    assert_eq!(
        px_text(pair(Px::floor(1, 3_000_000).unwrap()), 0, 0),
        "0.000000333333333"
    );
    assert_eq!(
        px_text(pair(Px::floor(123_456_789_012, 1).unwrap()), 0, 0),
        "123456789000"
    );
    assert_eq!(
        px_text(pair(Px::floor(999_999_999_9, 1).unwrap()), 0, 1),
        "1000000000"
    );
}

const HISTORY: &str = "{ history(last: 100) { seq what amount } }";
const ORDERS: &str = "{ orders { id expires auto } }";

/// A VIEW LETS GO OF ITS QUERY WHILE THE READ IT WAITS FOR IS OUT (a page
/// opens its queries anew when the session is said; a tab is left): the
/// query's task ends where it waits. Met on a node: the next query that
/// wanted the same waited for ever for a read nobody was making.
#[test]
fn a_query_let_go_of_while_its_read_is_out_does_not_keep_the_next_one_waiting_and_what_it_read_is_read(
) {
    let mut host = Host::with_market();
    host.chain
        .transfer(
            "alice",
            BASE,
            &Address::wallet("alice"),
            &Address::spot("alice"),
            500,
            "deposit",
        )
        .unwrap();
    host.block();
    host.hold = vec!["read", "read_at"];
    let first = host.open(HISTORY);
    assert!(host.quiet(&first), "it waits for its page");
    assert_eq!(host.held_out(), 1, "the page of history is out");
    host.close(first);
    let second = host.open(HISTORY);
    // The node answers: the page nobody waits for any more, and the one the second query asked for.
    host.answer_held();
    let answer = host
        .answers(&second)
        .pop()
        .map(|(_, _, answer)| answer["data"]["history"].clone());
    let rows = answer
        .as_ref()
        .and_then(|rows| rows.as_array())
        .map(|rows| {
            rows.iter()
                .map(|row| row["amount"].clone())
                .collect::<Vec<_>>()
        });
    assert_eq!(
        rows,
        Some(vec![json!(500)]),
        "the second query is answered, with the record the node has: {answer:?}"
    );

    // And where the next query is ALREADY WAITING for that read when the first is let go of (the app as
    // new; the record is not final, so it is read again): it is woken there and then, and reads itself.
    host.sign_in("alice");
    host.hold = vec!["read", "read_at"];
    let (one, two) = (host.open(HISTORY), host.open(HISTORY));
    assert_eq!(host.held_out(), 1, "one read for the two");
    host.close(one);
    assert_eq!(
        host.held_out(),
        2,
        "the one that waited asks for the page itself"
    );
    host.answer_held();
    assert_eq!(host.latest(&two)["history"][0]["amount"], json!(500));
}

/// Alice's resting order with a time an hour ahead (its record is on the device): the host, and the time.
fn an_order_with_a_time() -> (Host, u32) {
    let mut host = Host::with_market();
    let expires = host.chain.time + 3600;
    let order = (Order {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 40_000,
        limit: RatioInput {
            quote: 260,
            base: 100,
        },
        kind: "STANDARD".into(),
        expires: Some(expires),
        auto: false,
    },);
    assert_eq!(
        host.intent("place_limit", psio::to_pssz(&order)).state,
        state::APPLIED
    );
    host.block();
    (host, expires)
}

/// THE DEVICE'S RECORDS ARE READ WHEN THE APP OPENS (at the host's word of who is signed in). A query that
/// comes while that reading is out does not go ahead without them: an order's time would be missing from
/// its answer.
#[test]
fn a_query_opened_while_the_opening_reads_the_devices_records_waits_for_them() {
    let (mut host, expires) = an_order_with_a_time();
    // The app opens again on this device (the module is new, the device's records stand), and the device is
    // slow: its answers are on their way.
    host.hold = vec!["table_get", "table_range"];
    host.sign_in("alice");
    let first = host.open(ORDERS);
    let waited = host.quiet(&first) && host.held_out() > 0;
    host.answer_held();
    assert_eq!(
        (waited, host.latest(&first)["orders"][0]["expires"].clone()),
        (true, json!(expires)),
        "it waits for the device's records, and says the order's time"
    );
}

/// The same where a QUERY reads the device's own records (the opening's reading failed, so the first query
/// that comes reads them): let go of while it reads, it leaves them to be read for the next query, which
/// does not go ahead without them.
#[test]
fn a_query_let_go_of_while_the_devices_records_are_read_leaves_them_to_be_read_for_the_next() {
    let (mut host, expires) = an_order_with_a_time();
    // The app opens again on this device (the module is new, the device's records stand); the reading at
    // its opening fails.
    host.fail_tables = true;
    host.sign_in("alice");
    host.fail_tables = false;
    host.hold = vec!["table_get", "table_range"];
    let first = host.open(ORDERS);
    assert!(host.quiet(&first), "it waits for the device's records");
    assert!(host.held_out() > 0);
    host.close(first);
    let second = host.open(ORDERS);
    // (Not answered ahead of the records: an order's time would be missing from the answer.)
    assert!(host.quiet(&second), "the second waits for the records too");
    host.answer_held();
    assert_eq!(host.latest(&second)["orders"][0]["expires"], json!(expires));
    // And two queries opened together: the second waits for the first one's reading, and both say the time.
    host.fail_tables = true;
    host.sign_in("alice");
    host.fail_tables = false;
    host.hold = vec!["table_get", "table_range"];
    let (one, two) = (host.open(ORDERS), host.open(ORDERS));
    assert!(host.quiet(&one) && host.quiet(&two));
    host.answer_held();
    assert_eq!(
        (
            host.latest(&one)["orders"][0]["expires"].clone(),
            host.latest(&two)["orders"][0]["expires"].clone()
        ),
        (json!(expires), json!(expires))
    );
}

/// A LONG ROW OF DIFFERENT WANTS IS NOT A WANT THAT CANNOT BE HELD. A view asks for markets far down the list:
/// the pages before them are read one after another, more of them than one answer has rounds, each a want of
/// its own. The row goes on in the next answer and comes to its end; nothing of it is said to have failed.
#[test]
fn a_page_far_down_a_long_list_is_reached_page_after_page_and_nothing_is_said_to_have_failed() {
    let mut host = Host::start();
    // 1,350 markets: one pair at 1,350 fees (the same pair at another fee is a market of its own).
    for fee in 0..1_350u32 {
        host.chain
            .act(
                "carol",
                &Action::CreateMarket {
                    base: BASE,
                    quote: QUOTE,
                    base_amount: 10_000,
                    quote_amount: 10_000,
                    fee_ppm: fee,
                    base_name: String::new(),
                    quote_name: String::new(),
                },
            )
            .unwrap();
    }
    host.block();
    host.reads_taken();
    let far = host.open("{ markets(first: 100, after: \"1300\") { id } }");
    let answer = host.latest_response(&far);
    assert!(
        answer
            .get("errors")
            .is_none_or(|e| e.is_null() || e.as_array().is_some_and(|a| a.is_empty())),
        "{answer}"
    );
    let ids: Vec<u64> = answer["data"]["markets"]
        .as_array()
        .expect("the page")
        .iter()
        .map(|m| m["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, (1_301..=1_350).collect::<Vec<u64>>());
    // (Thirteen pages after the first: more than the rounds of one answer. Each was read once.)
    let pages: Vec<String> = host
        .reads_taken()
        .into_iter()
        .filter(|read| read.contains("markets("))
        .collect();
    assert_eq!(pages.len(), 13, "{pages:?}");
}
