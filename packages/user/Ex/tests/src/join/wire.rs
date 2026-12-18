//! EVERY QUERY TEXT THE PLUGIN SENDS (client-plugin/src/wire.rs), asked of
//! the REAL query service `ex+1` and of the mock for the same state, along a
//! seeded stream of the model's actions played on both. Three things are
//! held of every answer: the two parse into the plugin's types; the parsed
//! values are equal; and the JSON is equal field by field (a u64 as a
//! number or as its digits). Every place they part is listed, not the first.
//!
//! The events are held by the rig at every block: the chain's bytes are the
//! mock's (`Rig::roll`).

use super::rig::Rig;
use super::*;
use ex_client_plugin::wire;
use psibase::*;

/// One text asked of both: the service's answer as the plugin reads it.
/// A text the plugin cannot read the service's answer to ends the test.
fn read<T: PartialEq + std::fmt::Debug>(rig: &mut Rig, what: &str, reader: Option<&str>, text: &str, parse: impl Fn(&[u8]) -> Result<T, String>) -> T {
    let (real, mock) = rig.both(what, reader, text);
    let service = parse(real.as_bytes()).unwrap_or_else(|e| panic!("{what}: the plugin cannot read the service's answer: {e}\n{text}\n{real}"));
    let mocked = parse(mock.as_bytes()).unwrap_or_else(|e| panic!("{what}: the plugin cannot read the mock's answer: {e}\n{text}\n{mock}"));
    if service != mocked {
        let block = rig.mock.block;
        rig.differences.entry(format!("{what}: as the plugin reads it")).or_insert_with(|| format!("block {block}: {service:?} != {mocked:?}"));
    }
    service
}

/// Every text of wire.rs that the state gives arguments for.
fn ask_all(w: &mut World) -> usize {
    let rig = &mut w.rig;
    let block = rig.head();
    let tokens: Vec<u32> = rig.mock.model.ledger.tokens.keys().copied().collect();
    let mut asked = 0;
    let mut count = |_: &dyn std::any::Any| asked += 1;

    count(&read(rig, "list", None, &wire::base_query(), |b| wire::base(b, block)));
    count(&read(rig, "list handover", None, &wire::markets_query(None), wire::markets));
    count(&read(rig, "list page", None, &wire::markets_query(Some(1)), wire::markets));
    count(&read(rig, "list page past the end", None, &wire::markets_query(Some(2)), wire::markets));
    for market in [1u32, 2] {
        let open = read(rig, "market", None, &wire::open_query(market, 100), |b| wire::open(b, block)).expect("the market");
        count(&open);
        // Two levels a side: where a side has more, its next page by the cursor the plugin uses.
        let short = read(rig, "market, two levels a side", None, &wire::open_query(market, 2), |b| wire::open(b, block)).expect("the market");
        for side in [0u8, 1] {
            if let Some(worst) = short.sides[side as usize].worst(side) {
                count(&read(rig, "book page", None, &wire::book_query(market, side, worst, 2), wire::book_page));
            }
        }
        // The tape: the newest page, an older page, and the handover read
        // from nothing, from a trade that is on the tape, and from the
        // plugin's own mark (the last seq a block can have).
        let newest = open.tape.keys().next_back().copied();
        count(&read(rig, "trades", None, &wire::trades_query(market, (block as u64 + 1) << 32), wire::trades));
        if let Some(seq) = newest {
            count(&read(rig, "trades before", None, &wire::trades_query(market, seq), wire::trades));
            let first = open.tape.keys().next().copied().unwrap();
            count(&read(rig, "tradesAfter a trade", None, &wire::trades_after_query(market, first), wire::trades_after));
        }
        count(&read(rig, "tradesAfter 0", None, &wire::trades_after_query(market, 0), wire::trades_after));
        let mark = ((open.index_block as u64) << 32) | 0xffff_ffff;
        count(&read(rig, "tradesAfter a block's end", None, &wire::trades_after_query(market, mark), wire::trades_after));
        for interval in [60u32, 300, 900, 3600, 14_400, 86_400] {
            let (_, candles) = read(rig, "candles", None, &wire::candles_query(market, interval, None), wire::candles);
            if let Some(newest) = candles.iter().map(|c| c.start).max() {
                count(&read(rig, "candles before", None, &wire::candles_query(market, interval, Some(newest)), wire::candles));
            }
            let (_, points) = read(rig, "poolPoints", None, &wire::points_query(market, interval, None), wire::points);
            if let Some(newest) = points.iter().map(|p| p.start).max() {
                count(&read(rig, "poolPoints before", None, &wire::points_query(market, interval, Some(newest)), wire::points));
            }
            count(&(candles, points));
        }
    }
    // A market there is not: null, and the plugin reads that as none.
    assert_eq!(read(rig, "no such market", None, &wire::open_query(99, 100), |b| wire::open(b, block)), None);

    for person in PEOPLE {
        let (mine, _) = read(rig, "mine", Some(person), &wire::mine_query(person, &tokens), |b| wire::mine(b, block, person, &tokens));
        if let Some(first) = mine.orders.keys().next() {
            count(&read(rig, "orders page", Some(person), &wire::orders_query(person, &first.to_string()), wire::orders_page));
        }
        count(&read(rig, "spot", Some(person), &wire::spot_query(person, &tokens[..2]), |b| wire::spot_rows(b, &tokens[..2])));
        count(&mine);
    }
    asked
}

/// What the plugin sends and one of the two does not answer.
fn asked_and_refused(w: &mut World) {
    let rig = &mut w.rig;
    let tokens: Vec<u32> = rig.mock.model.ledger.tokens.keys().copied().collect();
    rig.both("mine, asked by another", Some(BOB), &wire::mine_query(ALICE, &tokens));
    rig.both("mine, asked by nobody", None, &wire::mine_query(ALICE, &tokens));
    rig.both("transfers", Some(ALICE), &wire::transfers_query(ALICE, None));
    rig.both("transfers before", Some(ALICE), &wire::transfers_query(ALICE, Some(7 << 32)));
}

/// Where the real query service and the mock part, and what is said there.
const EXPECTED: [(&str, &str); 4] = [
    // `known`: the service answers whether `after` IS a record of the tape
    // (false for 0 and for the plugin's own mark, a block's last seq); the
    // mock answers whether nothing after it left the tape. The plugin does
    // not read `known`. Contract list (16) settles it (in flight elsewhere).
    ("tradesAfter 0.public.tradesAfter.known", "the service says false, the other true"),
    ("tradesAfter a block's end.public.tradesAfter.known", "the service says false, the other true"),
    // `me.transfers` is not built on this tree's token service: the real
    // one says so, the mock answers from its own log. The history walk is
    // therefore tested on the mock only.
    ("transfers: answered or refused", "not built: the token service's range read of transfers"),
    ("transfers before: answered or refused", "not built: the token service's range read of transfers"),
];

#[psibase::test_case(packages("Tokens", "Ex"))]
fn every_query_the_plugin_sends_is_answered_by_the_service_as_by_the_mock(chain: Chain) -> Result<(), Error> {
    let mut w = World::with_markets(chain);
    let mut asked = ask_all(&mut w);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut done, mut refused, mut trades, mut days) = (0, 0, 0, 0);
    for step in 0..240 {
        let who = PEOPLE[rng.below(3) as usize];
        for action in w.action(&mut rng, who).unwrap_or_default() {
            match w.rig.act(who, &action) {
                Ok(out) => {
                    done += 1;
                    trades += out.events.iter().filter(|e| matches!(e, model::Event::Traded { .. })).count();
                }
                Err(_) => refused += 1,
            }
        }
        // Now and then most of a day passes between two blocks.
        if rng.below(40) == 0 {
            days += 1;
            w.rig.roll_after(50_000);
        }
        if step % 12 == 11 {
            asked += ask_all(&mut w);
        }
    }
    asked_and_refused(&mut w);
    eprintln!("NOTE join wire: {done} actions done, {refused} refused, {trades} trades, {days} days passed, {asked} answers read from both");
    assert!(done > 150 && refused > 5 && trades > 40 && days > 2, "the stream is too thin to say anything: {done} done, {refused} refused, {trades} trades, {days} days");
    for (what, service, mock) in &w.rig.refusals {
        eprintln!("NOTE join wire: both refuse {what}: the service {service:?}, the mock {mock:?}");
    }
    // The person's root is the person's: asked by another or by nobody, both refuse.
    let refused: Vec<&str> = w.rig.refusals.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(refused, ["mine, asked by another", "mine, asked by nobody"]);
    assert!(w.rig.refusals.iter().all(|(_, service, mock)| service == mock && service.starts_with("permission denied")), "{:?}", w.rig.refusals);
    // WHERE THE TWO PART TODAY, each known and said (packages/user/Ex/README.md):
    // anything else, or one of these gone, fails here.
    let parted: Vec<(&str, &str)> = w.rig.differences.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let known = |path: &str, says: &str| parted.iter().any(|(k, v)| *k == path && v.contains(says));
    assert!(parted.len() == EXPECTED.len() && EXPECTED.iter().all(|(path, says)| known(path, says)), "the real query service and the mock part elsewhere than said: {:#?}", w.rig.differences);
    w.rig.b.sound();
    Ok(())
}
