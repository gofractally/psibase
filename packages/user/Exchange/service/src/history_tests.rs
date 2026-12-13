//! An account's history at the exchange (`history` of the query service):
//! whose it is answered to, that a taker's and a maker's side of one fill
//! are each in the right account's and in nobody else's, that it pages,
//! and that the `activity` events alone keep a page of it current.
use super::event_tests::{sent, Sent};
use super::*;
use exchange_core::events::{activity, Event};

const ROW: &str = "eventId market kind side price amount other item time blockNum";

fn history(user: &str, more: &str) -> String {
    format!("{{history(user:\"{user}\"{more}){{edges{{cursor node{{{ROW}}}}} pageInfo{{hasNextPage hasPreviousPage endCursor}}}}}}")
}

/// A history's rows as (kind, side, price, amount, other), newest first.
fn rows(reply: &Value) -> Vec<(u64, bool, String, String, String)> {
    assert!(!was_refused(reply), "{reply}");
    reply["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let n = &e["node"];
            (
                n["kind"].as_u64().unwrap(),
                n["side"].as_bool().unwrap(),
                digits(&n["price"]),
                digits(&n["amount"]),
                digits(&n["other"]),
            )
        })
        .collect()
}

#[psibase::test_case(packages("Exchange"))]
fn a_history_is_its_accounts_own_and_a_fill_is_in_the_takers_and_the_makers_and_nobody_elses(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    // The maker's order rests; the taker sells into it; the maker collects.
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 90, 900_000)
        .get()?;
    let (used, got, _) = Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 60_000, 0, 64)
        .get()?;
    let paid = Wrapper::push_from(&chain, alice)
        .settle(f.market, true, 90)
        .get()?;
    assert!(used > 0 && got > 0 && paid > 0);
    chain.finish_block();

    // The taker's: its execution, what it gave and what it got.
    let his = asked(&chain, Some(trader), &history("trader", ""));
    assert_eq!(
        rows(&his),
        [(
            activity::TRADE as u64,
            true,
            "0".to_string(),
            used.to_string(),
            got.to_string()
        )]
    );
    let node = &his["data"]["history"]["edges"][0]["node"];
    assert_eq!(node["market"].as_u64(), Some(f.market));
    assert!(digits(&node["time"]).parse::<u64>().unwrap() > 0);
    assert!(node["blockNum"].as_u64().unwrap() > 0);
    // The maker's: the proceeds of the fill at the order's price, and
    // before it the order coming to rest. Newest first.
    let hers = asked(&chain, Some(alice), &history("alice", ""));
    assert_eq!(
        rows(&hers),
        [
            (
                activity::ORDER_PROCEEDS as u64,
                true,
                "90".to_string(),
                "0".to_string(),
                paid.to_string()
            ),
            (
                activity::ORDER_PLACED as u64,
                true,
                "90".to_string(),
                "900000".to_string(),
                "0".to_string()
            ),
        ]
    );
    // Somebody who did nothing here has nothing (the fixture's deposits
    // are transfers in the token ledger and are in ITS history).
    assert_eq!(rows(&asked(&chain, Some(bob), &history("bob", ""))), []);
    // Nobody else's: not another account's, not with no session.
    assert!(was_refused(&asked(
        &chain,
        Some(bob),
        &history("alice", "")
    )));
    assert!(was_refused(&asked(
        &chain,
        Some(trader),
        &history("alice", "")
    )));
    assert!(was_refused(&asked(&chain, None, &history("alice", ""))));
    assert!(was_refused(&asked(&chain, None, &history("trader", ""))));
    // One market's: the same rows where it is this market, none of another.
    let one = format!(", market:{}", f.market);
    assert_eq!(
        rows(&asked(&chain, Some(alice), &history("alice", &one))),
        rows(&hers)
    );
    assert_eq!(
        rows(&asked(
            &chain,
            Some(alice),
            &history("alice", ", market:999")
        )),
        []
    );
    assert!(was_refused(&asked(
        &chain,
        Some(alice),
        &history("alice", ", market:0")
    )));
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn a_history_is_read_a_hundred_rows_at_a_time_from_its_newest(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let alice = account!("alice");
    // 53 orders placed and taken back: 106 rows, each price once.
    for i in 0..53_u64 {
        Wrapper::push_from(&chain, alice)
            .limit(f.market, true, 40 + i, 400_000)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .cancel(f.market, true, 40 + i)
            .get()?;
    }
    // Another account's rows lie among hers and are never come to.
    Wrapper::push_from(&chain, account!("bob"))
        .limit(f.market, true, 30, 300_000)
        .get()?;
    chain.finish_block();
    let first = asked(&chain, Some(alice), &history("alice", ", first:1000"));
    let page = rows(&first);
    assert_eq!(page.len(), 100);
    assert_eq!(first["data"]["history"]["pageInfo"]["hasNextPage"], true);
    assert_eq!(
        page[0],
        (
            activity::ORDER_CANCELLED as u64,
            true,
            "92".to_string(),
            "400000".to_string(),
            "0".to_string()
        )
    );
    let end = first["data"]["history"]["pageInfo"]["endCursor"]
        .as_str()
        .unwrap()
        .to_string();
    let second = asked(
        &chain,
        Some(alice),
        &history("alice", &format!(", after:\"{end}\"")),
    );
    let rest = rows(&second);
    assert_eq!(rest.len(), 6);
    assert_eq!(second["data"]["history"]["pageInfo"]["hasNextPage"], false);
    assert_eq!(
        rest[5],
        (
            activity::ORDER_PLACED as u64,
            true,
            "40".to_string(),
            "400000".to_string(),
            "0".to_string()
        )
    );
    // Strictly older, no row twice: the cursors fall.
    let ids = |reply: &Value| -> Vec<u64> {
        reply["data"]["history"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["cursor"].as_str().unwrap().parse().unwrap())
            .collect()
    };
    let all: Vec<u64> = ids(&first).into_iter().chain(ids(&second)).collect();
    assert!(all.windows(2).all(|w| w[0] > w[1]));
    // A small page, and what is not a cursor.
    let three = asked(&chain, Some(alice), &history("alice", ", first:3"));
    assert_eq!(rows(&three), page[..3]);
    assert!(was_refused(&asked(
        &chain,
        Some(alice),
        &history("alice", ", after:\"x'; --\"")
    )));
    Ok(())
}

/// A page of history kept by events alone: each `activity` sent to the
/// account goes on top. Reads nothing else.
fn apply(
    page: &mut Vec<(u64, bool, String, String, String)>,
    user: AccountNumber,
    events: &[Sent],
) {
    for s in events {
        if let Event::Activity(a) = &s.event {
            assert_eq!(
                s.readers,
                Some(vec![AccountNumber::new(a.owner)]),
                "the record goes to its owner alone"
            );
            if a.owner == user.value {
                page.insert(
                    0,
                    (
                        a.kind as u64,
                        a.side,
                        a.price.to_string(),
                        a.amount.to_string(),
                        a.other.to_string(),
                    ),
                );
            }
        }
    }
}

#[psibase::test_case(packages("Exchange"))]
fn the_activity_events_alone_keep_a_history_current(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob, trader, lender) = (
        account!("alice"),
        account!("bob"),
        account!("trader"),
        account!("lender"),
    );
    let _ = sent(&chain);
    let mut pages: Vec<(
        AccountNumber,
        &str,
        Vec<(u64, bool, String, String, String)>,
    )> = [
        (alice, "alice"),
        (bob, "bob"),
        (trader, "trader"),
        (lender, "lender"),
    ]
    .into_iter()
    .map(|(a, name)| (a, name, rows(&asked(&chain, Some(a), &history(name, "")))))
    .collect();
    let mut kinds = std::collections::BTreeSet::new();
    let mut step = |pages: &mut Vec<(
        AccountNumber,
        &str,
        Vec<(u64, bool, String, String, String)>,
    )>| {
        let events = sent(&chain);
        for s in &events {
            if let Event::Activity(a) = &s.event {
                kinds.insert(a.kind);
            }
        }
        for (account, name, page) in pages.iter_mut() {
            apply(page, *account, &events);
            assert_eq!(
                *page,
                rows(&asked(&chain, Some(*account), &history(name, ""))),
                "{name}"
            );
        }
    };
    // Every action that can add a row, each followed by the comparison.
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 90, 900_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 60_000, 0, 64)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, alice)
        .settle(f.market, true, 90)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, alice)
        .cancel(f.market, true, 90)
        .get()?;
    step(&mut pages);
    // A limit order that crosses on its way in: an execution, then a rest.
    Wrapper::push_from(&chain, bob)
        .limit(f.market, false, 120, 5_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, trader)
        .limit(f.market, true, 125, 1_250_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, lender)
        .lend(f.market, true, 500_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, lender)
        .lend(f.market, false, 50_000_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, lender)
        .unlend(f.market, true, 1_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, bob)
        .addliq(f.market, 1_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, bob)
        .remliq(f.market, 500)
        .get()?;
    step(&mut pages);
    let stop = Wrapper::push_from(&chain, alice)
        .stop(f.market, true, 50, 10_000)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, alice).cancelstop(stop).get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, alice)
        .borrow(f.market, true, 50, 1)
        .get()?;
    step(&mut pages);
    Wrapper::push_from(&chain, alice)
        .repay(f.market, true, 50, 1)
        .get()?;
    step(&mut pages);
    // Actions that are nobody's own doing add no row.
    Wrapper::push_from(&chain, bob).process(f.market).get()?;
    step(&mut pages);
    for kind in [
        activity::TRADE,
        activity::ORDER_PLACED,
        activity::ORDER_CANCELLED,
        activity::ORDER_PROCEEDS,
        activity::STOP_PLACED,
        activity::STOP_CANCELLED,
        activity::LENT,
        activity::UNLENT,
        activity::BORROWED,
        activity::REPAID,
        activity::LIQUIDITY_ADDED,
        activity::LIQUIDITY_REMOVED,
    ] {
        assert!(
            kinds.contains(&kind),
            "no action of this test recorded kind {kind}"
        );
    }
    assert!(!pages[0].2.is_empty() && !pages[2].2.is_empty());
    Ok(())
}
