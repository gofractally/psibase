//! EVERY QUERY TEXT THE PLUGIN SENDS (client-plugin/src/wire.rs), asked of
//! the REAL query service `ex+1` and of the mock for the same state, along a
//! seeded stream of the model's actions played on both. Three things are
//! held of every answer: the two parse into the plugin's types; the parsed
//! values are equal; and the JSON is equal field by field (a u64 as a
//! number or as its digits). Every place they part is listed, not the first.
//!
//! WHAT THE TOKEN SERVICE LOGGED OF THE EXCHANGE'S TRANSFERS is held too:
//! its own `transfersIn` for the party `ex` (no counterparty: that read it
//! answers), each record through `ex+1`'s row of it and the plugin's
//! reader, against the mock's log.
//!
//! The events are held by the rig at every block: the chain's bytes are the
//! mock's (`Rig::roll`).

use super::super::bench::acct;
use super::rig::Rig;
use super::*;
use ex_client_plugin::wire;
use psibase::*;

/// One text asked of both: the service's answer as the plugin reads it.
/// A text the plugin cannot read the service's answer to ends the test.
fn read<T: PartialEq + std::fmt::Debug>(
    rig: &mut Rig,
    what: &str,
    reader: Option<&str>,
    text: &str,
    parse: impl Fn(&[u8]) -> Result<T, String>,
) -> T {
    let (real, mock) = rig.both(what, reader, text);
    let service = parse(real.as_bytes()).unwrap_or_else(|e| {
        panic!("{what}: the plugin cannot read the service's answer: {e}\n{text}\n{real}")
    });
    let mocked = parse(mock.as_bytes()).unwrap_or_else(|e| {
        panic!("{what}: the plugin cannot read the mock's answer: {e}\n{text}\n{mock}")
    });
    if service != mocked {
        let block = rig.mock.block;
        rig.differences
            .entry(format!("{what}: as the plugin reads it"))
            .or_insert_with(|| format!("block {block}: {service:?} != {mocked:?}"));
    }
    service
}

/// Every text of wire.rs that the state gives arguments for.
fn ask_all(w: &mut World) -> usize {
    let rig = &mut w.rig;
    let block = rig.head();
    let mut asked = 0;
    let mut count = |_: &dyn std::any::Any| asked += 1;

    count(&read(rig, "list", None, &wire::base_query(), |b| {
        wire::base(b, block)
    }));
    count(&read(
        rig,
        "list handover",
        None,
        &wire::markets_query(None),
        wire::markets,
    ));
    count(&read(
        rig,
        "list page",
        None,
        &wire::markets_query(Some(1)),
        wire::markets,
    ));
    count(&read(
        rig,
        "list page past the end",
        None,
        &wire::markets_query(Some(2)),
        wire::markets,
    ));
    for market in [1u32, 2] {
        let open = read(rig, "market", None, &wire::open_query(market, 100), |b| {
            wire::open(b, block)
        })
        .expect("the market");
        count(&open);
        // Two levels a side: where a side has more, its next page by the cursor the plugin uses.
        let short = read(
            rig,
            "market, two levels a side",
            None,
            &wire::open_query(market, 2),
            |b| wire::open(b, block),
        )
        .expect("the market");
        for side in [0u8, 1] {
            if let Some(worst) = short.sides[side as usize].worst(side) {
                count(&read(
                    rig,
                    "book page",
                    None,
                    &wire::book_query(market, side, worst, 2),
                    wire::book_page,
                ));
            }
        }
        // The tape: the newest page, an older page, and the handover read
        // from nothing, from a trade that is on the tape, and from the
        // plugin's own mark (the last seq a block can have).
        let newest = open.tape.keys().next_back().copied();
        count(&read(
            rig,
            "trades",
            None,
            &wire::trades_query(market, (block as u64 + 1) << 32),
            wire::trades,
        ));
        if let Some(seq) = newest {
            count(&read(
                rig,
                "trades before",
                None,
                &wire::trades_query(market, seq),
                wire::trades,
            ));
            let first = open.tape.keys().next().copied().unwrap();
            count(&read(
                rig,
                "tradesAfter a trade",
                None,
                &wire::trades_after_query(market, first),
                wire::trades_after,
            ));
        }
        count(&read(
            rig,
            "tradesAfter 0",
            None,
            &wire::trades_after_query(market, 0),
            wire::trades_after,
        ));
        let mark = ((open.index_block as u64) << 32) | 0xffff_ffff;
        count(&read(
            rig,
            "tradesAfter a block's end",
            None,
            &wire::trades_after_query(market, mark),
            wire::trades_after,
        ));
        for interval in [60u32, 300, 900, 3600, 14_400, 86_400] {
            let (_, candles) = read(
                rig,
                "candles",
                None,
                &wire::candles_query(market, interval, None),
                wire::candles,
            );
            if let Some(newest) = candles.iter().map(|c| c.start).max() {
                count(&read(
                    rig,
                    "candles before",
                    None,
                    &wire::candles_query(market, interval, Some(newest)),
                    wire::candles,
                ));
            }
            let (_, points) = read(
                rig,
                "poolPoints",
                None,
                &wire::points_query(market, interval, None),
                wire::points,
            );
            if let Some(newest) = points.iter().map(|p| p.start).max() {
                count(&read(
                    rig,
                    "poolPoints before",
                    None,
                    &wire::points_query(market, interval, Some(newest)),
                    wire::points,
                ));
            }
            count(&(candles, points));
        }
    }
    // A market there is not: null, and the plugin reads that as none.
    assert_eq!(
        read(
            rig,
            "no such market",
            None,
            &wire::open_query(99, 100),
            |b| wire::open(b, block)
        ),
        None
    );

    for person in PEOPLE {
        let number = played::number(person);
        let (mine, _) = read(rig, "mine", Some(person), &wire::mine_query(number), |b| {
            wire::mine(b, block, number)
        });
        // THE ONE SUBSCRIPTION'S TEXT (list (17)(ii)): every part under its own name in one query. Both
        // answer it, and each part read out of the answer is what the part's own query is answered with.
        let texts = [
            ("base", wire::base_query()),
            ("m1", wire::open_query(1, 100)),
            ("m2", wire::open_query(2, 100)),
            ("mine", wire::mine_query(number)),
        ]
        .map(|(name, text)| (name.to_string(), text));
        let together = read(
            rig,
            "the one subscription",
            Some(person),
            &wire::union_query(&texts),
            |b| {
                let mut all = wire::parts(b)?;
                Ok((
                    wire::base(&all.body("base", "public")?, block)?,
                    wire::open(&all.body("m1", "public")?, block)?,
                    wire::open(&all.body("m2", "public")?, block)?,
                    wire::mine(&all.body("mine", "me")?, block, number)?.0,
                ))
            },
        );
        let alone = (
            read(rig, "list", None, &wire::base_query(), |b| {
                wire::base(b, block)
            }),
            read(rig, "market", None, &wire::open_query(1, 100), |b| {
                wire::open(b, block)
            }),
            read(rig, "market", None, &wire::open_query(2, 100), |b| {
                wire::open(b, block)
            }),
            mine.clone(),
        );
        assert_eq!(
            together, alone,
            "{person}: the parts of the one subscription's answer, and each part's own"
        );
        count(&together);
        if let Some(first) = mine.orders.keys().next() {
            count(&read(
                rig,
                "orders page",
                Some(person),
                &wire::orders_query(number, &first.to_string()),
                wire::orders_page,
            ));
        }
        count(&mine);
    }
    asked
}

/// What the plugin sends and one of the two does not answer.
fn asked_and_refused(w: &mut World) {
    let rig = &mut w.rig;
    rig.both(
        "mine, asked by another",
        Some(BOB),
        &wire::mine_query(played::number(ALICE)),
    );
    rig.both(
        "mine, asked by nobody",
        None,
        &wire::mine_query(played::number(ALICE)),
    );
    // The person's transfers with the exchange are the person's too: the same refusal, before the token
    // service is asked anything.
    rig.both(
        "transfers, asked by another",
        Some(BOB),
        &wire::transfers_query(played::number(ALICE), None),
    );
    rig.both(
        "transfers, asked by nobody",
        None,
        &wire::transfers_query(played::number(ALICE), None),
    );
    // Asked by the person: both ANSWER, and answer NO ROW (`PAIR_READS_EMPTY`), newest and before a time.
    for (what, before) in [("transfers", None), ("transfers before", Some(7 << 32))] {
        let (service, mock) = rig.both(
            what,
            Some(ALICE),
            &wire::transfers_query(played::number(ALICE), before),
        );
        for (who, body) in [("the service", service), ("the mock", mock)] {
            let said: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                said["data"]["me"]["transfers"],
                serde_json::json!({ "rows": [], "upTo": 0, "more": false }),
                "{what}: {who}: {PAIR_READS_EMPTY}: {body}"
            );
        }
    }
}

/// Where the real query service and the mock part, and what is said there:
/// nowhere. (`me.transfers` is the token service's range read of the pair
/// on both: `PAIR_READS_EMPTY`.)
const EXPECTED: [(&str, &str); 0] = [];

/// OPEN (2026-12-19, with the owner). The token service answers one pair's
/// transfers from the pair's chain, which holds only the transfers of rows
/// opened with `Terms::LINKS`; a pair with no chain reads EMPTY and
/// nothing is refused (Tokens/query-service, `transfersIn`). `ex` opens
/// its rows without the bit (service/src/rules.rs, `TERMS_SPOT`), so the
/// read of a person's transfers with the exchange answers no row on a
/// chain, though the person has them
/// ([`the_token_services_log_is_the_mocks`]: the party's own read holds
/// them). The mock's token service answers the same where no trustee
/// links (`MockTokens::links`). Red the day the rows are linked.
pub const PAIR_READS_EMPTY: &str = "the pair (ex, a person) has no chain: ex's rows are not linked";

/// THE TOKEN SERVICE'S LOG OF THE EXCHANGE'S TRANSFERS WITH PEOPLE against
/// the mock's: the newest pages `ex` is a party of, read by the token
/// service's own `transfersIn` as one of `ex`'s services reads it (no
/// counterparty: the read it answers today), and of them the transfers a
/// person is a party of, which are what a pair's read would give. (The
/// others are the exchange's own, between its rows: a share token's issue
/// passes the issuer's row first, which the mock does not play.) Each
/// record goes through `ex+1`'s row of it (`r_ex::transfer_row`: the
/// data's pjson made text) and the plugin's reader (`memo::decode`), for
/// every person, and must be the mock's record read the same way: the
/// token, the amount, the memo, the time, the kinds of both rows, and
/// every figure of the data. (A seq's low half is the token service's own
/// count; the mock's is its own.) The rows that were held, as the plugin
/// reads the token service's, newest first.
pub(super) fn the_token_services_log_is_the_mocks(
    rig: &mut Rig,
    people: &[&str],
) -> Vec<wire::JTransfer> {
    use ex_client_plugin::memo;
    use psibase::services::tokens::Seq;
    let ex = crate::Wrapper::SERVICE;
    // (Whose a transfer is, is held by NUMBER: the token service's record has the accounts' numbers, the
    // mock's the model's names.)
    let people_are: Vec<AccountNumber> = people.iter().map(|person| acct(person)).collect();
    let persons = |accounts: [AccountNumber; 4]| accounts.iter().any(|a| people_are.contains(a));
    let (mut real, mut before) = (Vec::new(), Seq::NONE);
    for _ in 0..4 {
        let page = r_tokens::Wrapper::push_from(&rig.b.chain, ex)
            .transfersIn(ex, None, None, before, 100)
            .get()
            .expect("the token service answers a party's own read");
        real.extend(
            page.transfers
                .iter()
                .map(ex_pkg::r_ex::transfer_row)
                .filter(|r| persons([r.from.0, r.from.1, r.to.0, r.to.1])),
        );
        before = page.last;
        if !page.more {
            break;
        }
    }
    let (mut mock, mut before) = (Vec::new(), 0);
    for _ in 0..4 {
        let page = rig
            .mock
            .tokens
            .transfers_in("ex", None, None, before, 100)
            .unwrap();
        mock.extend(
            page.transfers
                .iter()
                .filter(|r| {
                    persons([
                        acct(&r.from.trustee),
                        acct(&r.from.beneficiary),
                        acct(&r.to.trustee),
                        acct(&r.to.beneficiary),
                    ])
                })
                .cloned(),
        );
        before = page.last;
        if !page.more {
            break;
        }
    }
    let address = |trustee: String, beneficiary: String, kind: u8, tag: u64| serde_json::json!({ "trustee": trustee, "beneficiary": beneficiary, "kind": kind, "tag": tag.to_string() });
    let mut held = Vec::new();
    for (row, mocked) in real.iter().zip(&mock) {
        let of = |a: (AccountNumber, AccountNumber, u8, u64)| {
            address(a.0.to_string(), a.1.to_string(), a.2, a.3)
        };
        let service: wire::JTransfer = serde_json::from_value(serde_json::json!({ "seq": 0, "time": row.time, "tokenId": row.token_id, "from": of(row.from), "to": of(row.to), "amount": row.amount, "memo": row.memo, "data": row.data })).expect("a row the plugin reads");
        let at =
            |a: &model::Address| address(a.trustee.clone(), a.beneficiary.clone(), a.kind, a.tag);
        let other: wire::JTransfer = serde_json::from_value(serde_json::json!({ "seq": 0, "time": mocked.time(), "tokenId": mocked.token, "from": at(&mocked.from), "to": at(&mocked.to), "amount": mocked.amount, "memo": mocked.memo, "data": mocked.data })).unwrap();
        assert_eq!(row.flags, mocked.flags, "{row:?} != {mocked:?}");
        for person in people {
            assert_eq!(
                memo::decode(&service, played::number(person), played::number("ex")),
                memo::decode(&other, played::number(person), played::number("ex")),
                "for {person}: the token service's {row:?} != the mock's {mocked:?}"
            );
        }
        held.push(service);
    }
    held
}

/// The mock keeps the tape the index keeps: its ring's length is a hand
/// copy in a crate that does not link the index (red when either changes).
#[test]
fn the_mocks_tape_is_as_long_as_the_index_ring() {
    assert_eq!(
        ex_mock_backends::ex::TAPE_KEPT,
        ex_pkg::ex_index::tape::TAPE
    );
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn every_query_the_plugin_sends_is_answered_by_the_service_as_by_the_mock(
    chain: Chain,
) -> Result<(), Error> {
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
                    trades += out
                        .events
                        .iter()
                        .filter(|e| matches!(e, model::Event::Traded { .. }))
                        .count();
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
    // The person's root is the person's: asked by another or by nobody, both refuse, the orders and the
    // transfers alike, in the same words.
    let refused: Vec<&str> = w.rig.refusals.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(
        refused,
        [
            "mine, asked by another",
            "mine, asked by nobody",
            "transfers, asked by another",
            "transfers, asked by nobody"
        ]
    );
    assert!(
        w.rig
            .refusals
            .iter()
            .all(|(_, service, mock)| service == mock
                && service
                    == "permission denied: this is answered to 'alice1' only, signed in to ex"),
        "{:?}",
        w.rig.refusals
    );
    // WHERE THE TWO PART: nowhere. Anything that parts fails here.
    let parted: Vec<(&str, &str)> = w
        .rig
        .differences
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let known = |path: &str, says: &str| parted.iter().any(|(k, v)| *k == path && v.contains(says));
    assert!(
        parted.len() == EXPECTED.len() && EXPECTED.iter().all(|(path, says)| known(path, says)),
        "the real query service and the mock part elsewhere than said: {:#?}",
        w.rig.differences
    );
    w.rig.b.sound();
    // (Last: the read is a transaction of `ex`'s, in a block of its own.)
    let held = the_token_services_log_is_the_mocks(&mut w.rig, &PEOPLE).len();
    assert!(
        held >= 100,
        "too few of the exchange's transfers with people were held to the mock's: {held}"
    );
    Ok(())
}
