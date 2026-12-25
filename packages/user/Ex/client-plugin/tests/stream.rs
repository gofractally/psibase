//! live.md, whole: the picture the plugin keeps by the service's events
//! alone equals a fresh read after EVERY step of a long seeded stream of
//! actions (three people, two markets, the pool and the levels), and the
//! node was read only for the load. Then: a gap or a reset is exactly one
//! re-read.

mod common;
use common::*;
use ex_client_plugin::picture::{Base, Mine, Open, Picture};
use ex_client_plugin::wire;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const PEOPLE: [&str; 3] = ["alice", "bob", "carol"];
const QUERIES: [&str; 4] = [
    "{ markets { id pool { base quote shares } last { m x } day { start base } prevClose { m x } } stamp { block } }",
    "{ market(id: 1) { id pool { base quote } bestBid { m x } bestAsk { m x } last { m x } } book(market: 1) { side price { m x } remaining } trades(market: 1) { seq side base quote time } }",
    "{ orders { id market side price { m x } remaining claimable open } }",
    "{ balances { token { id } spot inOrders claimable } }",
];

/// A random action of `who`; none: nothing to do of that kind.
fn action(rng: &mut Rng, chain: &MockEx, who: &str) -> Option<Vec<Action>> {
    let market = 1 + rng.below(2) as u32;
    let mid = if market == 1 { 200 } else { 50 };
    let m = &chain.model.markets[&market];
    let mine: Vec<u64> = chain
        .model
        .orders
        .iter()
        .filter(|(_, o)| o.owner == who)
        .map(|(id, _)| *id)
        .collect();
    Some(match rng.below(100) {
        0..=39 => {
            let side = rng.below(2) as u8;
            // Bids below the pool's price and asks above it rest; some cross.
            let away = rng.below(24) as i64 - 3;
            let quote = if side == 0 { mid - away } else { mid + away };
            vec![limit(
                market,
                side,
                2_000 + rng.below(60_000),
                quote.max(1) as u64,
                100,
            )]
        }
        40..=64 => {
            let side = rng.below(2) as u8;
            let worst = if side == 0 { (1_000, 1) } else { (1, 1_000) };
            vec![take(
                market,
                side,
                500 + rng.below(120_000),
                worst.0,
                worst.1,
            )]
        }
        65..=74 => vec![Action::Cancel {
            order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)?,
        }],
        75..=84 => vec![Action::Claim {
            order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)?,
        }],
        85..=89 => vec![Action::EnterPool {
            market,
            base: rng.below(50_000),
            quote: rng.below(50_000),
            at_least: 0,
        }],
        90..=94 => {
            let held = chain
                .model
                .ledger
                .balance(&Address::spot(who), m.share_token);
            vec![Action::ExitPool {
                market,
                shares: held / (2 + rng.below(8)),
                at_least: Pair { base: 0, quote: 0 },
            }]
        }
        95..=96 => vec![Action::CancelAll { market }],
        _ => {
            let token = [BASE, QUOTE, OTHER][rng.below(3) as usize];
            vec![Action::TokensTransfer {
                token,
                from: Address::wallet(who),
                to: Address::spot(who),
                amount: 1 + rng.below(5_000),
            }]
        }
    })
}

/// A fresh read of everything the plugin holds, by the plugin's own
/// queries, as of the block that was finished last: nothing has happened
/// in the open one.
fn fresh(host: &Host, chain_time: u32) -> Picture {
    let mut chain = host.chain.clone();
    assert!(
        chain.blocks.last().is_none_or(|b| b.events.is_empty()),
        "a fresh read is made at a block's end"
    );
    // (The turn of the day goes by the newest chain time the plugin heard.)
    if chain_time > 0 {
        chain.time = chain_time;
    }
    let block = chain.head();
    let base: Base = wire::base(chain.answer(None, &wire::base_query()).as_bytes(), block).unwrap();
    let open: Open = wire::open(
        chain.answer(None, &wire::open_query(1, 100)).as_bytes(),
        block,
    )
    .unwrap()
    .unwrap();
    let (mine, _): (Mine, _) = wire::mine(
        chain
            .answer(Some("alice"), &wire::mine_query(number("alice")))
            .as_bytes(),
        block,
        number("alice"),
    )
    .unwrap();
    Picture {
        base: Some(base),
        open: [(1, open)].into(),
        mine: Some(mine),
    }
}

/// The world the stream starts in: two markets, a trade in the block that
/// is open (so the views' first answer has its pool and not yet its
/// price: that comes with the block's events), and alice's four views open.
fn opened() -> (Host, Vec<Query>) {
    let mut host = Host::with_market();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: OTHER,
            base_amount: 10_000_000,
            quote_amount: 5_000_000,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    host.act("bob", take(1, 0, 4_000, 1_000, 1)).unwrap();
    let queries: Vec<Query> = QUERIES.iter().map(|text| host.open(text)).collect();
    (host, queries)
}

/// The parts a subscription's text names, in its order.
fn parts_named(text: &str) -> Vec<&str> {
    let mut found: Vec<(usize, &str)> = [
        ("base: public {", "base"),
        ("m1: public {", "m1"),
        ("m2: public {", "m2"),
        ("mine: me(user: \"alice\") {", "mine"),
    ]
    .iter()
    .filter_map(|(mark, name)| text.find(mark).map(|at| (at, *name)))
    .collect();
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

/// The parts ONE query wants come into use together: one opening that names them all. (A view whose one query
/// reads the list, a market and the person's orders costs one opening, not one a part.)
#[test]
fn the_parts_one_query_wants_come_into_use_in_one_opening() {
    let mut host = Host::with_market();
    let all = host.open("{ markets { id } market(id: 1) { pool { base quote } } orders { id } }");
    let opened = host.subscribed_taken();
    let mut named: Vec<Vec<&str>> = opened.iter().map(|text| parts_named(text)).collect();
    named.iter_mut().for_each(|parts| parts.sort());
    assert_eq!(named, [vec!["base", "m1", "mine"]], "{opened:?}");
    assert_eq!(host.open_subscriptions(), opened, "and it stands");
    let said = host.latest(&all);
    assert!(
        host.followed(&all)
            && said["markets"].as_array().is_some_and(|m| m.len() == 1)
            && said["market"]["pool"]["base"].is_number()
            && said["orders"].is_array(),
        "{said}"
    );
}

/// LIST (17)(ii). A host keeps ONE subscription a service: a second one ends the first (the played host does
/// as both real ones, in their words). So the plugin holds one, whose text names every part in use, opened
/// anew when a part comes into use; and every part goes on following by its events.
#[test]
fn one_subscription_names_every_part_in_use_and_every_part_follows_by_it() {
    let mut host = Host::with_market();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: OTHER,
            base_amount: 10_000_000,
            quote_amount: 5_000_000,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    const LIST: &str = "{ markets { id pool { base quote } } }";
    const MARKET: &str =
        "{ market(id: 1) { pool { base quote } } book(market: 1) { side remaining } }";
    const ORDERS: &str = "{ orders { id remaining claimable } }";
    let list = host.open(LIST);
    let market = host.open(MARKET);
    let orders = host.open(ORDERS);
    let opened = host.subscribed_taken();
    assert_eq!(
        opened
            .iter()
            .map(|text| parts_named(text))
            .collect::<Vec<_>>(),
        [vec!["base"], vec!["base", "m1"], vec!["base", "m1", "mine"]],
        "{opened:?}"
    );
    assert_eq!(
        host.open_subscriptions(),
        [opened[2].clone()],
        "ONE stands at the host: the newest"
    );
    // Nothing of an older opening is taken for an end of the picture: every part is live.
    for query in [&list, &market, &orders] {
        host.latest(query);
        assert!(host.followed(query));
    }
    // EVERY PART FOLLOWS, by the one subscription's events: alice's order rests (the market's book, her
    // orders); bob takes it and into the pool (the list's row, the market's pool, her order's figures).
    host.act("alice", limit(1, 1, 30_000, 201, 100)).unwrap();
    host.block();
    assert_eq!(
        host.latest(&market)["book"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        host.latest(&orders)["orders"][0]["remaining"],
        serde_json::json!(30_000)
    );
    host.act("bob", take(1, 0, 60_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    let m = host.chain.model.markets[&1].clone();
    let pool = serde_json::json!({ "base": m.x, "quote": m.y });
    assert_eq!(
        host.latest(&list)["markets"][0]["pool"],
        pool,
        "the list follows"
    );
    let said = host.latest(&market);
    assert_eq!(
        (
            &said["market"]["pool"],
            said["book"].as_array().map(Vec::len)
        ),
        (&pool, Some(0)),
        "the market follows"
    );
    let said = host.latest(&orders);
    assert_eq!(
        said["orders"][0]["remaining"],
        serde_json::json!(0),
        "her orders follow"
    );
    assert!(
        said["orders"][0]["claimable"]
            .as_u64()
            .is_some_and(|c| c > 0),
        "{said}"
    );
    assert!(
        host.subscribed_taken().is_empty(),
        "and nothing was subscribed to for it"
    );
    // A PART THAT COMES INTO USE opens the one subscription anew, with its name beside the others.
    let other = host.open("{ market(id: 2) { pool { base quote } } }");
    let again = host.subscribed_taken();
    assert_eq!(
        again
            .iter()
            .map(|text| parts_named(text))
            .collect::<Vec<_>>(),
        [vec!["base", "m1", "mine", "m2"]],
        "{again:?}"
    );
    assert_eq!(host.open_subscriptions(), again, "still one");
    host.act("bob", take(2, 0, 10_000, 1_000, 1)).unwrap();
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    let (one, two) = (
        host.chain.model.markets[&1].clone(),
        host.chain.model.markets[&2].clone(),
    );
    assert_eq!(
        host.latest(&other)["market"]["pool"],
        serde_json::json!({ "base": two.x, "quote": two.y })
    );
    assert_eq!(
        host.latest(&market)["market"]["pool"],
        serde_json::json!({ "base": one.x, "quote": one.y }),
        "the older parts follow on"
    );
    // A PART LET GO OF opens nothing: the subscription stands, and the next opening does not name it.
    host.close(market);
    assert!(host.subscribed_taken().is_empty());
    assert_eq!(host.open_subscriptions(), again);
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    let one = host.chain.model.markets[&1].clone();
    assert_eq!(
        host.latest(&list)["markets"][0]["pool"],
        serde_json::json!({ "base": one.x, "quote": one.y }),
        "the list's row of that market follows on"
    );
    host.close(other);
    let market = host.open(MARKET);
    let anew = host.subscribed_taken();
    assert_eq!(
        anew.iter()
            .map(|text| parts_named(text))
            .collect::<Vec<_>>(),
        [vec!["base", "mine", "m1"]],
        "market 2 is named no more: {anew:?}"
    );
    assert_eq!(
        host.latest(&market)["market"]["pool"],
        serde_json::json!({ "base": one.x, "quote": one.y })
    );
    assert!(
        host.slept.is_empty(),
        "no pause of the plugin's own: {:?}",
        host.slept
    );
}

#[test]
fn the_picture_kept_by_events_equals_a_fresh_read_after_every_step_and_nothing_is_read_again() {
    let (mut host, queries) = opened();
    // THE LOAD: ONE subscription stands, and its text names the three parts. It was opened anew as each
    // view's parts came into use (the list; the open market; the person), and the host ended each older one.
    let subscribed = host.subscribed_taken();
    assert_eq!(
        subscribed
            .iter()
            .map(|text| parts_named(text))
            .collect::<Vec<_>>(),
        [vec!["base"], vec!["base", "m1"], vec!["base", "m1", "mine"]],
        "{subscribed:?}"
    );
    assert_eq!(
        host.open_subscriptions(),
        [subscribed[2].clone()],
        "one stands: the newest"
    );
    assert!(
        host.reads_taken().is_empty(),
        "nothing but the subscriptions is read before a later block is heard"
    );
    // The person's balances are the wallet's to say: ONE live query on it, for the tokens of the two markets.
    assert_eq!(host.wallet.opened.len(), 1, "{:?}", host.wallet.opened);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut done, mut refused, mut trades, mut fills, mut days) = (0, 0, 0, 0, 0);
    let (mut balances, mut said_balances, mut moved) = (host.latest(&queries[3]), 0, 0);
    for step in 0..700 {
        for _ in 0..1 + rng.below(3) {
            let who = PEOPLE[rng.below(3) as usize];
            let Some(actions) = action(&mut rng, &host.chain, who) else {
                continue;
            };
            for a in actions {
                match host.act(who, a) {
                    Ok(out) => {
                        done += 1;
                        trades += out
                            .events
                            .iter()
                            .filter(|e| matches!(e, ex_model::Event::Traded { .. }))
                            .count();
                    }
                    Err(_) => refused += 1,
                }
            }
        }
        // Now and then a day passes between two blocks.
        let seconds = if rng.below(60) == 0 {
            days += 1;
            50_000
        } else {
            1 + rng.below(90) as u32
        };
        host.block_after(seconds);
        let held = ex_client_plugin::held();
        if let Err(why) = agrees(&held, &fresh(&host, held.chain_time())) {
            panic!("step {step}: {why}");
        }
        fills += held
            .mine
            .as_ref()
            .unwrap()
            .orders
            .values()
            .filter(|o| o.earned > 0)
            .count();
        // THE BALANCES A VIEW IS GIVEN are the ledger's rows after every block: by the wallet's answers alone.
        let said = host.answers(&queries[3]);
        said_balances += said.len();
        if let Some((_, _, newest)) = said.into_iter().next_back() {
            moved += (newest["data"]["balances"] != balances["balances"]) as usize;
            balances = newest["data"].clone();
        }
        let rows = balances["balances"].as_array().unwrap();
        for token in [BASE, QUOTE, OTHER] {
            let row = host
                .chain
                .model
                .ledger
                .balance(&Address::spot("alice"), token);
            let shown = rows
                .iter()
                .find(|b| b["token"]["id"] == token)
                .map(|b| b["spot"].as_u64().unwrap());
            assert_eq!(
                shown,
                Some(row),
                "step {step}: the exchange balance of token {token}"
            );
        }
    }
    eprintln!("NOTE stream: {done} actions done, {refused} refused, {trades} trades, {fills} filled-order observations, {days} days passed");
    assert!(
        done > 800 && trades > 150 && fills > 300 && days > 3,
        "the stream is too thin to say anything"
    );
    // EVENTS ONLY: in 700 blocks the node was not read once (the load costs the subscription and nothing
    // after it), and nothing was subscribed to again.
    assert_eq!(host.reads_taken(), Vec::<String>::new());
    assert!(host.subscribed_taken().is_empty());
    // And the wallet was asked ONCE: its one query stood, and said every change.
    assert_eq!((host.wallet.opened.len(), host.wallet.lives.len()), (1, 1));
    assert!(
        moved > 100,
        "the stream moves the person's balances: {moved}"
    );
    // And the views were told: each query was answered again along the way.
    for query in &queries[..3] {
        assert!(host.answers(query).len() > 50);
    }
    assert!(said_balances > 50);
}

/// THE NO-TIMER RULE. A subscription that ended (a fork, a lost socket, a
/// node that refused) leaves its part not live, and NOTHING leaves the
/// plugin for it: no pause, no retry, no second subscription, however long
/// it lasts. The person's press subscribes again, each part once, and the
/// new answers replace what was held.
#[test]
fn after_a_subscription_ended_nothing_is_asked_until_the_person_presses() {
    let (mut host, queries) = opened();
    host.block();
    host.block();
    host.subscribed_taken();
    host.reads_taken();
    // While the subscriptions are gone the chain moves on (a fork: other blocks).
    host.act("bob", limit(1, 1, 30_000, 230, 100)).unwrap();
    host.act("alice", limit(1, 0, 20_000, 180, 100)).unwrap();
    host.end_subscriptions("reset");
    host.latest(&queries[0]);
    assert!(!host.followed(&queries[0]), "the views are told: not live");
    // Blocks, minutes, an hour: no request of any kind leaves the plugin.
    host.block();
    host.block_after(120);
    host.wait(3_600_000);
    assert_eq!(
        (host.subscribed_taken(), host.reads_taken()),
        (Vec::<String>::new(), Vec::<String>::new()),
        "nothing is asked again by itself"
    );
    assert!(
        host.slept.is_empty(),
        "no pause of the plugin's own: {:?}",
        host.slept
    );
    assert!(host.open_subscriptions().is_empty() && host.held_subscriptions() == 0);
    // THE PRESS: ONE subscription, which names every part in use.
    assert_eq!(
        host.view("refresh", psio::to_pssz(&()))
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    let again = host.subscribed_taken();
    assert_eq!(again.len(), 1, "ONE subscription: {again:?}");
    assert!(
        [
            "base: public {",
            "m1: public {",
            "mine: me(user: \"alice\") {"
        ]
        .iter()
        .all(|part| again[0].contains(part)),
        "{again:?}"
    );
    assert!(host.slept.is_empty());
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    host.latest(&queries[0]);
    assert!(host.followed(&queries[0]), "the views are told: live again");
    // And it goes on by events.
    host.reads_taken();
    host.act("carol", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    assert!(host.subscribed_taken().is_empty());
}

/// The same for a subscription that ended BEFORE IT SAID ANYTHING (the node
/// refused it): its fields fail in the node's words, nothing is asked again
/// by itself, and a view opening a query (a navigation) asks once more.
#[test]
fn a_subscription_the_node_refused_is_asked_again_only_by_a_navigation() {
    let mut host = Host::with_market();
    host.refuse_subscriptions = Some("the node is closing".into());
    let markets = host.open("{ markets { id } stamp { block } }");
    let first = host.latest_response(&markets);
    assert!(
        first["errors"][0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("the node is closing")),
        "{first}"
    );
    assert_eq!(host.subscribed_taken().len(), 1);
    host.block();
    host.block_after(60);
    host.wait(3_600_000);
    assert_eq!(
        (host.subscribed_taken(), host.reads_taken()),
        (Vec::<String>::new(), Vec::<String>::new()),
        "refused: not asked again by itself"
    );
    assert!(
        host.slept.is_empty(),
        "no pause of the plugin's own: {:?}",
        host.slept
    );
    // The node answers again; still nothing by itself; a view opens a query: asked once, answered.
    host.refuse_subscriptions = None;
    host.block();
    assert!(host.subscribed_taken().is_empty());
    let orders = host.open("{ markets { id } }");
    assert_eq!(host.subscribed_taken().len(), 1);
    assert_eq!(
        host.latest_response(&orders)["data"]["markets"][0]["id"],
        serde_json::json!(1)
    );
    assert_eq!(
        host.latest_response(&markets)["data"]["markets"][0]["id"],
        serde_json::json!(1)
    );
    assert!(host.followed(&markets));
}

/// THE BLOCK THE VIEWS OPENED IN IS HEARD WHOLE. A subscription's answer is of the blocks that are finished,
/// and the next block's events follow it from that block's first event. Here a trade is made, the views open,
/// and another trade is made, all in one block: the answer holds neither trade in what the index says (the
/// list's last price and day, the open market's tape), both come by the block's events, each is counted
/// once, and nothing is read for it.
#[test]
fn the_trades_of_the_block_the_views_opened_in_are_each_in_the_picture_once_and_nothing_is_read() {
    // (bob's take is in the open block, before the views.)
    let (mut host, _queries) = opened();
    let before = ex_client_plugin::held();
    assert_eq!(
        (
            before.base.as_ref().unwrap().markets[&1].day,
            before.open[&1].tape.len()
        ),
        (None, 0),
        "the answer is of the finished blocks: no trade yet"
    );
    // The rest of the same block: a trade after the views opened.
    host.act("carol", take(1, 1, 2_000, 1, 1_000)).unwrap();
    for step in 0..4 {
        host.block();
        let held = ex_client_plugin::held();
        if let Err(why) = agrees(&held, &fresh(&host, held.chain_time())) {
            panic!("step {step}: {why}");
        }
        if step == 0 {
            assert_eq!(held.open[&1].tape.len(), 2, "both trades of the block");
        }
        host.act("bob", take(1, 0, 3_000 + step, 1_000, 1)).unwrap();
        host.act("carol", take(2, 1, 2_000 + step, 1, 1_000))
            .unwrap();
    }
    host.block();
    // What the day's volume must be is the model's own events, not another read.
    let traded: Vec<u64> = host
        .chain
        .blocks
        .iter()
        .flat_map(|b| b.events.iter())
        .filter_map(|e| match e {
            ex_model::Event::Traded {
                market: 1, base, ..
            } => Some(*base),
            _ => None,
        })
        .collect();
    let held = ex_client_plugin::held();
    assert_eq!(traded.len(), 6);
    assert_eq!(
        (
            held.base.unwrap().markets[&1].day.unwrap().base,
            held.open[&1].market.day.unwrap().base,
            held.open[&1].tape.len()
        ),
        (traded.iter().sum(), traded.iter().sum(), traded.len())
    );
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "nothing is read again"
    );
}

/// Contract lists 13, 14: `last` and a candle's open, high, low and close
/// are the price each trade REACHED (`px`), whatever its size; the amounts
/// are the volume. What they must be is worked out here from the model's
/// own events.
#[test]
fn the_last_price_and_the_days_candle_are_the_prices_the_trades_reached() {
    let (mut host, _queries) = opened();
    host.block();
    // Up, further up, down, and one atom (whose amounts would say another price altogether).
    for (side, amount) in [(0u8, 5_000u64), (0, 90_000), (1, 200_000), (0, 1)] {
        host.act(
            "bob",
            take(
                1,
                side,
                amount,
                if side == 0 { 1_000 } else { 1 },
                if side == 0 { 1 } else { 1_000 },
            ),
        )
        .unwrap();
        host.block();
    }
    let today = host.chain.time - host.chain.time % 86_400;
    let trades: Vec<(ex_model::math::Px, u64, u64)> = host
        .chain
        .blocks
        .iter()
        .flat_map(|b| b.events.iter())
        .filter_map(|e| match e {
            ex_model::Event::Traded {
                market: 1,
                px,
                base,
                quote,
                time,
                ..
            } if *time >= today => Some((*px, *base, *quote)),
            _ => None,
        })
        .collect();
    assert_eq!(trades.len(), 5, "the load's trade and four more");
    let pair = |p: ex_model::math::Px| (p.m, p.x);
    let (first, last) = (trades[0].0, trades[4].0);
    let (high, low) = (
        trades.iter().map(|t| t.0).max().unwrap(),
        trades.iter().map(|t| t.0).min().unwrap(),
    );
    assert!(
        low < first && first < high && last != high && last != low,
        "the stream moves the price both ways: {trades:?}"
    );
    let (dust_px, dust_base, dust_quote) = trades[4];
    assert_ne!(
        ex_model::math::Px::floor(dust_quote, dust_base),
        Some(dust_px),
        "the one-atom trade's amounts say another price"
    );
    let held = ex_client_plugin::held();
    for (part, m) in [
        ("the open market", &held.open[&1].market),
        ("the list", &held.base.as_ref().unwrap().markets[&1]),
    ] {
        assert_eq!(m.last, Some(pair(last)), "{part}: last");
        let day = m.day.unwrap();
        assert_eq!(
            (day.open, day.high, day.low, day.close),
            (pair(first), pair(high), pair(low), pair(last)),
            "{part}: the candle's prices"
        );
        assert_eq!(
            (day.base, day.quote),
            (
                trades.iter().map(|t| t.1).sum(),
                trades.iter().map(|t| t.2).sum()
            ),
            "{part}: the volume"
        );
    }
    assert_eq!(
        held.open[&1]
            .tape
            .values()
            .next_back()
            .map(|t| (t.base, t.quote, t.px)),
        Some((dust_base, dust_quote, pair(dust_px))),
        "on the tape"
    );
}

/// Contract list 13: an emptied generation says so and leaves the picture;
/// the level's next generation has a number never used in the market; and
/// the late event of the OLD generation (its last maker collecting after
/// the level was offered again) does not land on the new one.
#[test]
fn a_late_event_of_an_old_generation_does_not_land_on_the_levels_new_one() {
    let (mut host, _queries) = opened();
    host.block();
    let at = |held: &Picture| held.open[&1].sides[1].levels.values().next().copied();
    // carol's ask is the level's first generation; bob buys it whole: the generation is closed, carol not yet paid.
    let made = host.act("carol", limit(1, 1, 30_000, 260, 100)).unwrap();
    let carols = made
        .events
        .iter()
        .find_map(|e| {
            if let ex_model::Event::OrderChanged { order, .. } = e {
                Some(*order)
            } else {
                None
            }
        })
        .unwrap();
    host.block();
    let first = at(&ex_client_plugin::held()).expect("the level");
    host.act("bob", take(1, 0, 2_000_000, 1_000, 1)).unwrap();
    host.block();
    assert_eq!(
        at(&ex_client_plugin::held()),
        None,
        "filled: the level left the picture"
    );
    // (The price comes back under the level's, so that an ask there rests again.)
    host.act("bob", take(1, 1, 2_000_000, 1, 1_000)).unwrap();
    host.block();
    // alice offers at the same price: a new generation, with a number the market never used.
    host.act("alice", limit(1, 1, 50_000, 260, 100)).unwrap();
    host.block();
    let second = at(&ex_client_plugin::held()).expect("the level again");
    assert!(
        second.generation > first.generation,
        "{first:?} then {second:?}"
    );
    // carol collects: the old generation is swept and says R 0, S 0, closed.
    let swept = host.act("carol", Action::Claim { order: carols }).unwrap();
    let old = swept.events.iter().find_map(|e| match e {
        ex_model::Event::LevelChanged {
            generation,
            r: 0,
            s: 0,
            open: false,
            ..
        } => Some(*generation),
        _ => None,
    });
    assert_eq!(
        old,
        Some(first.generation),
        "the swept generation says so: {:?}",
        swept.events
    );
    host.block();
    let held = ex_client_plugin::held();
    assert_eq!(at(&held), Some(second), "alice's level stands");
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    // And alice's own order still follows its level.
    let mine = held
        .mine
        .as_ref()
        .unwrap()
        .orders
        .values()
        .next()
        .unwrap()
        .clone();
    assert_eq!(
        (mine.generation, mine.remaining, mine.open),
        (second.generation, 50_000, true)
    );
    assert_eq!(host.reads_taken(), Vec::<String>::new(), "nothing is read");
}

/// SHOWN = PAID, where nothing of the person's ORDER changes. alice and bob share an open ask; carol buys
/// most of it; each claims by his shares, and the two roundings leave ONE atom of what the level is due. bob
/// cancels: alice is ALONE, her order stands at its level's `acc` (by her shares she has earned nothing
/// more), and that atom is hers to collect. Her view says so from the event of bob's leaving (due 1, n 1).
/// She claims it: the action sends ONE event, the generation's `levelChanged` with due 0, and none for her
/// order, which is as it was. That event and her balance tell her view the claim went through: "to
/// collect" is 0 again, the atom is in her exchange balance, and nothing is read.
#[test]
fn a_lone_order_paid_up_is_shown_the_atom_left_and_its_claim_is_heard_from_the_level_alone() {
    let (mut host, queries) = opened();
    host.block();
    // (carol buys the pool up to the price the asks will rest at.)
    host.act("carol", take(1, 0, 100_000_000, 5, 2)).unwrap();
    host.block();
    let order_of = |out: &ex_model::Outcome| {
        out.events
            .iter()
            .find_map(|e| match e {
                ex_model::Event::OrderChanged { order, .. } => Some(*order),
                _ => None,
            })
            .unwrap()
    };
    let alices = order_of(&host.act("alice", limit(1, 1, 4_000_001, 5, 2)).unwrap());
    let bobs = order_of(&host.act("bob", limit(1, 1, 6_000_000, 5, 2)).unwrap());
    host.block();
    // 9,999,900 of the 10,000,001 at 2.5 (a price of the grid): 24,999,750 paid. By their shares bob has
    // earned 14,999,848 and alice 9,999,901: one atom less than was paid.
    host.act("carol", take(1, 0, 9_999_900, 5, 2)).unwrap();
    host.act("bob", Action::Claim { order: bobs }).unwrap();
    host.act("alice", Action::Claim { order: alices }).unwrap();
    host.block();
    host.act("bob", Action::Cancel { order: bobs }).unwrap();
    host.block();
    // THE CASE: alone, paid up by her shares, and an atom of the level's `due` left.
    let level = |host: &Host| {
        let o = &host.chain.model.orders[&alices];
        let g = &host.chain.model.levels[&(1, 1, o.price.rank())].gens[&o.g];
        (g.n, g.due, g.open, o.acc0 == g.acc)
    };
    assert_eq!(level(&host), (1, 1, true, true), "the case");
    let shown = |host: &mut Host, queries: &[Query]| {
        let orders = host.latest(&queries[2]);
        let mine = orders["orders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == alices)
            .expect("alice's order")
            .clone();
        let balances = host.latest(&queries[3]);
        let quote = balances["balances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["token"]["id"] == QUOTE)
            .expect("the quote token")
            .clone();
        (
            mine["claimable"].as_u64().unwrap(),
            quote["claimable"].as_u64().unwrap(),
            quote["spot"].as_u64().unwrap(),
        )
    };
    let (to_collect, in_all, spot) = shown(&mut host, &queries);
    assert_eq!((to_collect, in_all), (1, 1), "shown: the atom that is paid");
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    let before = held.mine.as_ref().unwrap().orders[&alices].clone();
    assert_eq!(before.earned, 1);
    // THE CLAIM: one atom paid, one event, and it is the level's.
    let claimed = host.act("alice", Action::Claim { order: alices }).unwrap();
    assert!(
        matches!(
            claimed.events[..],
            [ex_model::Event::LevelChanged {
                due: 0,
                n: 1,
                open: true,
                ..
            }]
        ),
        "{:?}",
        claimed.events
    );
    host.block();
    assert_eq!(level(&host), (1, 0, true, true));
    assert_eq!(
        shown(&mut host, &queries),
        (0, 0, spot + 1),
        "nothing more to collect, and the atom is in her exchange balance"
    );
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    let after = held.mine.as_ref().unwrap().orders[&alices].clone();
    assert_eq!(
        after,
        ex_client_plugin::picture::MyOrder {
            earned: 0,
            ..before
        },
        "the order is as it was, with nothing to collect"
    );
    // A second claim is `nothing done`.
    assert_eq!(
        host.act("alice", Action::Claim { order: alices }).err(),
        Some("nothing done".to_string())
    );
    assert_eq!(host.reads_taken(), Vec::<String>::new(), "nothing is read");
}
