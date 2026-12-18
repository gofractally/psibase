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
    "{ markets { id pool { base quote shares } last { quote base } day { start base } prevClose { quote base } } stamp { block live } }",
    "{ market(id: 1) { id pool { base quote } bestBid { m x } bestAsk { m x } last { quote base } } book(market: 1) { side price { m x } remaining } trades(market: 1) { seq side base quote time } }",
    "{ orders { id market side price { m x } remaining claimable open } }",
    "{ balances { token { id } spot inOrders claimable } }",
];

/// A random action of `who`; none: nothing to do of that kind.
fn action(rng: &mut Rng, chain: &MockEx, who: &str) -> Option<Vec<Action>> {
    let market = 1 + rng.below(2) as u32;
    let mid = if market == 1 { 200 } else { 50 };
    let m = &chain.model.markets[&market];
    let mine: Vec<u64> = chain.model.orders.iter().filter(|(_, o)| o.owner == who).map(|(id, _)| *id).collect();
    Some(match rng.below(100) {
        0..=39 => {
            let side = rng.below(2) as u8;
            // Bids below the pool's price and asks above it rest; some cross.
            let away = rng.below(24) as i64 - 3;
            let quote = if side == 0 { mid - away } else { mid + away };
            vec![limit(market, side, 2_000 + rng.below(60_000), quote.max(1) as u64, 100)]
        }
        40..=64 => {
            let side = rng.below(2) as u8;
            let worst = if side == 0 { (1_000, 1) } else { (1, 1_000) };
            vec![take(market, side, 500 + rng.below(120_000), worst.0, worst.1)]
        }
        65..=74 => vec![Action::Cancel { order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)? }],
        75..=84 => vec![Action::Claim { order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)? }],
        85..=89 => vec![Action::EnterPool { market, base: rng.below(50_000), quote: rng.below(50_000), at_least: 0 }],
        90..=94 => {
            let held = chain.model.ledger.balance(&Address::spot(who), m.share_token);
            vec![Action::ExitPool { market, shares: held / (2 + rng.below(8)), at_least: Pair { base: 0, quote: 0 } }]
        }
        95..=96 => vec![Action::CancelAll { market }],
        _ => {
            let token = [BASE, QUOTE, OTHER][rng.below(3) as usize];
            vec![Action::TokensTransfer { token, from: Address::wallet(who), to: Address::spot(who), amount: 1 + rng.below(5_000) }, Action::Report { token }]
        }
    })
}

/// A fresh read of everything the plugin holds, as of now, by the
/// plugin's own queries (the index having caught up).
fn fresh(host: &Host, chain_time: u32) -> Picture {
    let mut chain = host.chain.clone();
    chain.index_late = false;
    // (The turn of the day goes by the newest chain time the plugin heard.)
    if chain_time > 0 {
        chain.time = chain_time;
    }
    let block = chain.head();
    let tokens: Vec<u32> = chain.model.ledger.tokens.keys().copied().collect();
    let base: Base = wire::base(chain.answer(None, &wire::base_query()).as_bytes(), block).unwrap();
    let open: Open = wire::open(chain.answer(None, &wire::open_query(1, 100)).as_bytes(), block).unwrap().unwrap();
    let (mine, _): (Mine, _) = wire::mine(chain.answer(Some("alice"), &wire::mine_query("alice", &tokens)).as_bytes(), block, "alice", &tokens).unwrap();
    Picture { base: Some(base), open: [(1, open)].into(), mine: Some(mine) }
}

/// The first place where what is held and a fresh read part.
fn agrees(held: &Picture, fresh: &Picture) -> Result<(), String> {
    let (hb, fb) = (held.base.as_ref().ok_or("no list")?, fresh.base.as_ref().unwrap());
    if hb.max_levels != fb.max_levels {
        return Err("maxLevels".into());
    }
    if hb.markets.keys().ne(fb.markets.keys()) {
        return Err("which markets exist".into());
    }
    for (id, f) in &fb.markets {
        let h = &hb.markets[id];
        if (h.x, h.y, h.t, h.fx, h.fy) != (f.x, f.y, f.t, f.fx, f.fy) {
            return Err(format!("the list: the pool of market {id}: {:?} != {:?}", (h.x, h.y, h.t, h.fx, h.fy), (f.x, f.y, f.t, f.fx, f.fy)));
        }
        // (Until a block after the load is heard, what comes of trades waits for the handover: live.md 2.4.)
        if !hb.behind && (h.last, h.prev_close, h.day) != (f.last, f.prev_close, f.day) {
            return Err(format!("the list: last, prevClose, day of market {id}: {:?} != {:?}", (h.last, h.prev_close, h.day), (f.last, f.prev_close, f.day)));
        }
    }
    let (ho, fo) = (held.open.get(&1).ok_or("market 1 is not open")?, &fresh.open[&1]);
    let (h, f) = (&ho.market, &fo.market);
    if (h.x, h.y, h.t, h.fx, h.fy) != (f.x, f.y, f.t, f.fx, f.fy) {
        return Err("the open market's pool".into());
    }
    if ho.caught_up && (h.last, h.prev_close, h.day) != (f.last, f.prev_close, f.day) {
        return Err(format!("the open market's last, prevClose, day: {:?} != {:?}", (h.last, h.prev_close, h.day), (f.last, f.prev_close, f.day)));
    }
    for side in 0..2 {
        if ho.sides[side] != fo.sides[side] {
            return Err(format!("the book, side {side}: {:?} != {:?}", ho.sides[side], fo.sides[side]));
        }
        if ho.best(side as u8) != [f.best_bid, f.best_ask][side] {
            return Err(format!("the best price of side {side}"));
        }
    }
    // The tape: the plugin holds the newest 500, the fresh read the newest 100.
    let newest: Vec<_> = ho.tape.values().rev().take(fo.tape.len()).rev().collect();
    if ho.caught_up && newest != fo.tape.values().collect::<Vec<_>>() {
        return Err(format!("the tape: {} held, {} fresh", ho.tape.len(), fo.tape.len()));
    }
    let (hm, fm) = (held.mine.as_ref().ok_or("no person's part")?, fresh.mine.as_ref().unwrap());
    if hm.unknown != 0 {
        return Err("an order arrived before its level's figures".into());
    }
    if hm.orders != fm.orders {
        let odd = fm.orders.iter().find(|(id, o)| hm.orders.get(id) != Some(o)).map(|(id, o)| format!("{:?} != {o:?}", hm.orders.get(id)));
        let gone = hm.orders.keys().find(|id| !fm.orders.contains_key(id));
        return Err(format!("the person's orders: {odd:?}; held and not there: {gone:?}"));
    }
    if hm.spot != fm.spot {
        return Err(format!("the person's balances: {:?} != {:?}", hm.spot, fm.spot));
    }
    Ok(())
}

/// The world the stream starts in: two markets, a trade in the head block
/// (so the index is behind the load), and alice's four views open.
fn opened() -> (Host, Vec<Query>) {
    let mut host = Host::with_market();
    host.act("carol", Action::CreateMarket { base: BASE, quote: OTHER, base_amount: 10_000_000, quote_amount: 5_000_000, fee_ppm: 1000 }).unwrap();
    host.block();
    host.act("bob", take(1, 0, 4_000, 1_000, 1)).unwrap();
    let queries: Vec<Query> = QUERIES.iter().map(|text| host.open(text)).collect();
    (host, queries)
}

#[test]
fn the_picture_kept_by_events_equals_a_fresh_read_after_every_step_and_nothing_is_read_again() {
    let (mut host, queries) = opened();
    // THE LOAD: one subscription a part.
    let subscribed = host.subscribed_taken();
    assert_eq!(subscribed.len(), 3, "the list, the open market, the person: {subscribed:?}");
    assert!(host.reads_taken().is_empty(), "nothing but the subscriptions is read before a later block is heard");
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut done, mut refused, mut trades, mut fills, mut days) = (0, 0, 0, 0, 0);
    for step in 0..700 {
        for _ in 0..1 + rng.below(3) {
            let who = PEOPLE[rng.below(3) as usize];
            let Some(actions) = action(&mut rng, &host.chain, who) else { continue };
            for a in actions {
                match host.act(who, a) {
                    Ok(out) => {
                        done += 1;
                        trades += out.events.iter().filter(|e| matches!(e, ex_model::Event::Traded { .. })).count();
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
        fills += held.mine.as_ref().unwrap().orders.values().filter(|o| o.earned > 0).count();
        if step == 0 {
            assert!(host.reads.is_empty(), "the load's block went on: no later block was heard yet: {:?}", host.reads);
        }
        if step == 1 {
            assert!(!held.base.as_ref().unwrap().behind && held.open[&1].caught_up);
            // THE LOAD'S FIXED COST, now that a later block was heard: the
            // trades and the list rows the index had not at the load. Once each.
            let reads = host.reads_taken();
            assert_eq!(reads.len(), 2, "{reads:?}");
            assert_eq!(reads.iter().filter(|r| r.contains("tradesAfter")).count(), 1);
            assert_eq!(reads.iter().filter(|r| r.contains("markets(first: 100)")).count(), 1);
        }
    }
    eprintln!("NOTE stream: {done} actions done, {refused} refused, {trades} trades, {fills} filled-order observations, {days} days passed");
    assert!(done > 800 && trades > 150 && fills > 300 && days > 3, "the stream is too thin to say anything");
    // EVENTS ONLY: in 700 blocks the node was not read once more, and nothing was subscribed to again.
    assert_eq!(host.reads_taken(), Vec::<String>::new());
    assert!(host.subscribed_taken().is_empty());
    // And the views were told: each query was answered again along the way.
    for query in &queries {
        assert!(host.answers(query).len() > 50);
    }
}

#[test]
fn a_reset_is_exactly_one_re_read_of_each_part() {
    let (mut host, _queries) = opened();
    host.block();
    host.block();
    host.subscribed_taken();
    host.reads_taken();
    // While the subscriptions are gone the chain moves on (a fork: other blocks).
    host.act("bob", limit(1, 1, 30_000, 230, 100)).unwrap();
    host.act("alice", limit(1, 0, 20_000, 180, 100)).unwrap();
    host.end_subscriptions("reset");
    let again = host.subscribed_taken();
    assert_eq!(again.len(), 3, "one subscription a part, at once: {again:?}");
    let mut texts = again.clone();
    texts.dedup();
    assert_eq!(texts.len(), 3, "each part once");
    assert!(host.reads_taken().is_empty(), "the new answer replaces what was held: nothing else is read");
    assert!(host.slept.is_empty(), "no pause of the plugin's own");
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    // And it goes on by events.
    host.act("carol", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    let held = ex_client_plugin::held();
    agrees(&held, &fresh(&host, held.chain_time())).unwrap();
    assert!(host.subscribed_taken().is_empty());
}

/// live.md 2.4, the list: the trades of the block in which the one
/// handover read is made are in no row of that read (the index is a block
/// behind) and are counted from the events, once.
#[test]
fn the_trades_heard_while_the_list_waits_for_its_handover_are_counted_once() {
    let (mut host, _queries) = opened();
    for step in 0..4 {
        host.act("bob", take(1, 0, 3_000 + step, 1_000, 1)).unwrap();
        host.act("carol", take(2, 1, 2_000 + step, 1, 1_000)).unwrap();
        host.block();
        let held = ex_client_plugin::held();
        if let Err(why) = agrees(&held, &fresh(&host, held.chain_time())) {
            panic!("step {step}: {why}");
        }
        assert_eq!(held.base.as_ref().unwrap().behind, step == 0, "step {step}");
    }
    // What the day's volume must be is the model's own events, not another read.
    let traded: u64 = host.chain.blocks.iter().flat_map(|b| b.events.iter()).filter_map(|e| match e {
        ex_model::Event::Traded { market: 1, base, .. } => Some(*base),
        _ => None,
    }).sum();
    let held = ex_client_plugin::held();
    assert_eq!(held.base.unwrap().markets[&1].day.unwrap().base, traded);
    assert_eq!(host.reads_taken().len(), 2, "the handover, once");
}

/// Contract list 12: a trade under the minimum order at its own price is
/// on the tape and in the day's volume, and sets neither the last price
/// nor the candle's. The model says what the last price is.
#[test]
fn a_trade_under_the_minimum_order_is_in_the_volume_and_sets_no_price() {
    let (mut host, queries) = opened();
    host.block();
    host.act("bob", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block();
    let before = ex_client_plugin::held();
    let (last, day) = (before.open[&1].market.last.unwrap(), before.open[&1].market.day.unwrap());
    let model_last = host.chain.model.markets[&1].last.unwrap();
    assert_eq!(last, (model_last.quote, model_last.base));
    // One atom: the service takes it, and its rounded price is no price.
    let out = host.act("bob", take(1, 0, 1, 1_000, 1)).unwrap();
    let (base, quote) = out.events.iter().find_map(|e| match e {
        ex_model::Event::Traded { base, quote, .. } => Some((*base, *quote)),
        _ => None,
    }).expect("the dust trade is a trade");
    assert!(!ex_model::math::trade_counts(base, quote, 4), "the stream needs a trade under the minimum: {base} for {quote}");
    assert_ne!((quote as u128) * (last.1 as u128), (last.0 as u128) * (base as u128), "its own price is another");
    let model_last = host.chain.model.markets[&1].last.unwrap();
    assert_eq!((model_last.quote, model_last.base), last, "the model: the last price stays");
    host.block();
    let held = ex_client_plugin::held();
    for (part, m) in [("the open market", &held.open[&1].market), ("the list", &held.base.as_ref().unwrap().markets[&1])] {
        assert_eq!(m.last, Some(last), "{part}: last");
        let now = m.day.unwrap();
        assert_eq!((now.open, now.high, now.low, now.close), (day.open, day.high, day.low, day.close), "{part}: the candle's prices");
        assert_eq!((now.base, now.quote), (day.base + base, day.quote + quote), "{part}: the volume");
    }
    assert_eq!(held.open[&1].tape.values().next_back().map(|t| (t.base, t.quote)), Some((base, quote)), "on the tape");
    let _ = queries;
}
