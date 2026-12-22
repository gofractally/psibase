//! QUICK VISITS TO SEVERAL MARKETS, AND THEN A TRADE IN EACH: the cards of
//! the page the person comes back to still follow (issue 3035).
//!
//! The page keeps the list of markets open for as long as it stands; a
//! market's own page opens that market's book, tape and candles and lets
//! go of them when the person leaves. Each market come to is a part the
//! one subscription does not name yet, so the plugin opens the subscription
//! anew at every visit.
//!
//! WHAT IS PLAYED is the browser's host as it takes that: the main line's
//! `Supervisor/ui/src/host/host.ts` as of the commit 9ecce0bd71 (`cancelled`,
//! `letGo`, `subFailed`, `retryAfter`, `due`, `passOn`, `moment`; `events.ts`:
//! `subscribe`), by the played host's `browser`:
//!
//!   - a subscription the plugin lets go of within a second of its answer
//!     counts as come to nothing;
//!   - from then the app's next subscriptions are HELD, on no timer: the
//!     call stays open, the plugin is told nothing, and nothing is
//!     scheduled. They are passed on only at a moment of the app's page (it
//!     calls its plugin, or opens a live query) that comes after the wait
//!     (2 s after one, then 4 s, 8 s ...);
//!   - a subscription the HOST ends for a newer one is not counted.
//!
//! So a plugin that lets go of its subscription and then asks for the next
//! is held from the second visit on: its call is open and unanswered, what
//! it holds says it is followed, and nothing passes the call on while the
//! person does nothing more. THE CARDS STAND STILL AND THE PAGE SAYS
//! "LIVE", which is what the walk that found this saw for 77 s. One that
//! asks for the next and leaves the older one to the host is never held.
//!
//! Nothing here opens a query to learn what the page shows (that would be
//! a moment of the page's, and would pass on what is held): what is read is
//! what the page's own standing queries were answered with.
//!
//! WHAT IS NOT PLAYED: the played host answers a subscription the moment
//! it is sent; a node's answer takes a little longer. So nothing here says
//! what a later press does for a plugin that was held: whether what is
//! passed on then is let go of before its answer or after it (the host
//! counts only the second) is a matter of that moment's timing.

mod common;
use common::*;
use std::collections::BTreeMap;

const LIST: &str = "{ markets(first: 100) { id pool { base quote feeBase feeQuote shares } bestBid { m x } bestAsk { m x } last { m x } prevClose { m x } day { start base quote } } }";
const STAMP: &str = "{ stamp { block } }";
const ORDERS: &str = "{ orders { id market side remaining claimable open } }";
const BALANCES: &str = "{ balances { token { id } spot inOrders claimable } }";

/// What a market's own page opens.
fn market_queries(market: u32) -> [String; 3] {
    [
        format!("{{ book(market: {market}) {{ side price {{ m x }} remaining }} }}"),
        format!("{{ trades(market: {market}, last: 40) {{ seq side base quote time }} }}"),
        format!("{{ candles(market: {market}, interval: 60, last: 300) {{ start base quote }} }}"),
    ]
}

/// The page's standing queries, and what the list said last.
struct Page {
    list: Query,
    stamp: Query,
    /// (The person's orders: open for as long as the page stands.)
    _orders: Query,
    said: serde_json::Value,
    /// The device's time since the page stood (ms): the chain makes a block at every whole second of it.
    clock: u64,
}

/// Three markets (1: BASE/QUOTE, 2: BASE/OTHER, 3: QUOTE/OTHER), with an order of the person's in the first.
fn chain() -> Host {
    let mut host = Host::with_market();
    for (base, quote) in [(BASE, OTHER), (QUOTE, OTHER)] {
        host.act(
            "carol",
            Action::CreateMarket {
                base,
                quote,
                base_amount: 10_000_000,
                quote_amount: 5_000_000,
                fee_ppm: 1000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    }
    host.act("alice", limit(1, 1, 1_000, 300, 100)).unwrap();
    host.block();
    host.block();
    host
}

/// The page under the browser's rule, that has stood for five blocks: its one subscription has been kept.
fn page() -> (Host, Page) {
    let mut host = chain();
    // (The page opens its own queries in one turn, before the node has answered the first of them: nothing of
    // its load is a subscription let go of after its answer. Where the answer does come first:
    // `the_persons_orders_come_with_the_page_...`.)
    let mut page = Page {
        list: host.open(LIST),
        stamp: host.open(STAMP),
        _orders: host.open(ORDERS),
        said: serde_json::Value::Null,
        clock: 0,
    };
    host.browser = true;
    for _ in 0..5 {
        host.block();
    }
    page.said = host.latest(&page.list);
    (host, page)
}

/// Time passes on the device; the chain makes a block at every whole second.
fn pass(host: &mut Host, page: &mut Page, ms: u64) {
    assert_eq!(ms % 125, 0);
    for _ in 0..ms / 125 {
        host.wait(125);
        page.clock += 125;
        if page.clock % 1000 == 0 {
            host.block();
        }
    }
}

fn visit(host: &mut Host, market: u32) -> Vec<Query> {
    let mut open: Vec<Query> = market_queries(market)
        .iter()
        .map(|text| host.open(text))
        .collect();
    open.push(host.open(BALANCES));
    open
}

fn leave(host: &mut Host, open: Vec<Query>) {
    for query in open {
        host.close(query);
    }
}

/// Each market's pool, as the chain has it.
fn pools(host: &Host) -> BTreeMap<u64, (u64, u64)> {
    host.chain
        .model
        .markets
        .iter()
        .map(|(id, m)| (*id as u64, (m.x as u64, m.y as u64)))
        .collect()
}

/// Each market's pool as the page's list says it now, and whether the page says "live".
fn shown(host: &mut Host, page: &mut Page) -> (BTreeMap<u64, (u64, u64)>, bool) {
    if let Some((_, _, newest)) = host.answers(&page.list).pop() {
        page.said = newest["data"].clone();
    }
    let rows = page.said["markets"]
        .as_array()
        .expect("the list")
        .iter()
        .map(|m| {
            (
                m["id"].as_u64().unwrap(),
                (
                    m["pool"]["base"].as_u64().unwrap(),
                    m["pool"]["quote"].as_u64().unwrap(),
                ),
            )
        })
        .collect();
    (rows, host.followed(&page.stamp))
}

/// Somebody else buys in each market, in the open block.
fn a_trade_in_each(host: &mut Host) {
    for market in [1, 2, 3] {
        host.act("bob", take(market, 0, 10_000, 1_000, 1)).unwrap();
    }
}

/// Six round trips, landing page to a market and back, in a second and a half: an eighth of a second at each
/// market and at the landing page between two.
fn round_trips(host: &mut Host, page: &mut Page) {
    for market in [1, 2, 3, 1, 2, 1] {
        let open = visit(host, market);
        pass(host, page, 125);
        leave(host, open);
        pass(host, page, 125);
    }
}

/// The blocks, of the `blocks` that follow, at whose end the cards were not the chain's, each with the page's
/// word then (true: "live"). In each of them somebody trades in every market, and the person does nothing: the
/// page makes no call and opens no query.
fn blocks_not_followed(host: &mut Host, page: &mut Page, blocks: u32) -> Vec<(u32, bool)> {
    let mut stale = Vec::new();
    for block in 0..blocks {
        a_trade_in_each(host);
        let chain = pools(host);
        // (To the end of the open block, and no further.)
        let rest = 1000 - page.clock % 1000;
        pass(host, page, rest);
        let (cards, live) = shown(host, page);
        if cards != chain {
            stale.push((block, live));
        }
    }
    stale
}

// THE WALK'S PICTURE (issue 3035): two markets come to within a second, back at the landing page, and then
// nothing pressed. The cards follow every block of the 80 s after it. (A plugin that lets go of its subscription
// first is held by the host at the second market, with nothing to pass it on: every one of those blocks is
// missed, and the page says "live" at each.)
#[test]
fn after_a_second_market_within_a_second_the_cards_follow_every_block_with_nothing_pressed() {
    let (mut host, mut page) = page();
    for market in [2, 3] {
        let open = visit(&mut host, market);
        pass(&mut host, &mut page, 250);
        leave(&mut host, open);
    }
    assert_eq!(blocks_not_followed(&mut host, &mut page, 80), vec![]);
}

// (Six round trips in 1.5 s, as the walk that found it made them.)

#[test]
fn after_six_visits_in_a_second_and_a_half_the_cards_follow_a_trade_in_each_market() {
    let (mut host, mut page) = page();
    round_trips(&mut host, &mut page);
    assert_eq!(blocks_not_followed(&mut host, &mut page, 10), vec![]);
}

#[test]
fn the_host_holds_none_of_the_subscriptions_back_and_counts_none_as_come_to_nothing() {
    let (mut host, mut page) = page();
    round_trips(&mut host, &mut page);
    assert_eq!(
        (
            host.subscriptions_counted_failed(),
            host.subscriptions_held_back()
        ),
        (0, 0)
    );
}

#[test]
fn the_persons_orders_come_with_the_page_and_are_not_held_back_by_the_list_before_them() {
    // The page opens the list first; who is signed in is known a moment later, and the person's orders are
    // opened then: a part the subscription for the list does not name.
    let mut host = chain();
    host.browser = true;
    let _list = host.open(LIST);
    host.wait(125);
    let orders = host.open(ORDERS);
    // They are answered with the page (the person has one order): nothing is held at the host.
    let said = host.answers(&orders);
    assert_eq!(
        said.last()
            .map(|(_, _, answer)| answer["data"]["orders"].as_array().map(Vec::len)),
        Some(Some(1))
    );
}

#[test]
fn an_older_subscription_the_host_did_not_end_is_let_go_of_when_the_newer_one_came_to_nothing() {
    let (mut host, _page) = page();
    // The next subscription cannot be made ready: the host fails it before it is sent, and the one before
    // it is still the node's.
    host.fail_unsent = Some("the query could not be made ready".into());
    let _open = visit(&mut host, 2);
    // NOBODY LISTENS TO THE OLDER ONE ANY MORE: the plugin has let go of it.
    assert_eq!(host.open_subscriptions().len(), 0);
}

#[test]
fn while_the_host_has_not_sent_the_newer_subscription_the_older_one_is_kept_whatever_it_says() {
    let (mut host, mut page) = page();
    // The person comes to a market, and the host is not ready to send what that asks: a block goes by
    // meanwhile, with a trade in each market, which the older subscription is told of.
    host.making_ready = true;
    let _open = visit(&mut host, 2);
    a_trade_in_each(&mut host);
    pass(&mut host, &mut page, 1000);
    // It is the node's still: the plugin told the host nothing about it.
    assert_eq!(host.open_subscriptions().len(), 1);
}
