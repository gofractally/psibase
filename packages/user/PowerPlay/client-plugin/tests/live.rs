//! The plugin's live query with a played host: what is read of the node
//! and when, what the service's events change with nothing read, who is
//! told what, and what an answer says of itself.

mod common;

use common::*;
use powerplay_core::ui::PowerPlayUi;
use psibase_client_plugin::live::Live;
use serde_json::{json, Value};

const STAKE: &str = "{ window weight next token share sending }";

fn all() -> Prepared {
    Prepared::new(&format!(
        "query($w: [Int!]!) {{ state {{ token label precision pot newest windowSeconds targetWins maxBatch }} rounds(windows: $w) {{ window seed difficulty program token pot weight wins best finder opensAt closesAt mine {STAKE} }} me {{ account number token earned paid {{ token amount }} rounds {STAKE} more collecting }} }}"
    ))
}

fn rounds() -> Prepared {
    Prepared::new(&format!(
        "query($w: [Int!]!) {{ state {{ token label pot newest }} rounds(windows: $w) {{ window pot weight wins finder mine {STAKE} }} }}"
    ))
}

fn me() -> Prepared {
    Prepared::new(&format!(
        "{{ me {{ token earned rounds {STAKE} more collecting }} }}"
    ))
}

fn stake(window: u32, weight: u64, next: u64, share: u64) -> Value {
    json!({ "window": window, "weight": weight, "next": next, "token": TOKEN, "share": share, "sending": 0 })
}

/// Rounds 999 and 1,000 open; in 999 alice holds 20,000 of 80,000 and
/// bob the rest; alice has earned 1,234 and was paid 700 before.
fn mined() -> Host {
    let mut host = Host::start();
    host.node.newest = 1000;
    host.node.rounds.insert(999, opened(999));
    host.node.rounds.insert(1000, opened(1000));
    host.node.wins("alice", 999, 20_000, 5);
    host.node.wins("bob", 999, 60_000, 9);
    host.node.rounds.get_mut(&999).unwrap().finder = "bob".into();
    host.node.earned.insert("alice".into(), (TOKEN, 1_234));
    host.node.paid.insert("alice".into(), [(TOKEN, 700)].into());
    host
}

/// The newest item of a live query, and its `data`.
fn shown(host: &mut Host, query: &Prepared, page: u64) -> (Live, Value) {
    let item = host.shown(page);
    let data = query.data(&item);
    (item, data)
}

#[test]
fn what_a_query_selects_is_read_once_and_parts_of_it_are_answered_from_memory() {
    let mut host = mined();
    let query = all();
    let page = host.open_with(&query, r#"{"w":[1000, 999, 998]}"#);
    let (item, data) = shown(&mut host, &query, page);
    assert!(item.followed && !item.pending);
    assert_eq!(
        data["state"],
        json!({
            "token": TOKEN, "label": LABEL, "precision": 4, "pot": POT, "newest": 1000,
            "windowSeconds": 420, "targetWins": 28, "maxBatch": 16,
        })
    );
    // In the order asked; nothing where there is no round.
    let mine = stake(999, 20_000, 5, POT / 4);
    assert_eq!(
        data["rounds"],
        json!([
            {
                "window": 1000, "seed": vec![232u8; 32], "difficulty": 12, "program": vec![232u8 ^ 0xa5; 32],
                "token": TOKEN, "pot": POT, "weight": 0, "wins": 0, "best": vec![255u8; 32], "finder": "",
                "opensAt": 420_000, "closesAt": 420_840, "mine": null,
            },
            {
                "window": 999, "seed": vec![231u8; 32], "difficulty": 12, "program": vec![231u8 ^ 0xa5; 32],
                "token": TOKEN, "pot": POT, "weight": 80_000, "wins": 2, "best": vec![255u8; 32], "finder": "bob",
                "opensAt": 419_580, "closesAt": 420_420, "mine": mine,
            },
            null,
        ])
    );
    assert_eq!(
        data["me"],
        json!({
            // (A number above 2^53 is read as its digits.)
            "account": "alice", "number": account("alice").value.to_string(), "token": TOKEN, "earned": 1_234,
            "paid": [{ "token": TOKEN, "amount": 700 }],
            "rounds": [mine], "more": false, "collecting": false,
        })
    );
    // What anybody is told in one query, the person's own in another.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[0].contains(" state {")
            && host.reads[0].contains("rounds(windows: [998, 999, 1000])")
    );
    assert!(!host.reads[0].contains("alice"));
    assert!(host.reads[1].contains(r#"stakes(account: "alice", windows: [998, 999, 1000])"#));
    assert!(host.reads[1].contains(r#"held(account: "alice")"#));
    assert!(host.reads[1].contains(r#"paid(account: "alice")"#));
    // ONE subscription, and no pause asked.
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));

    // Queries that select parts of it send nothing to the node.
    for (text, values) in [
        ("{ state { pot } me { earned paid { amount } } }", "{}"),
        (
            "query($w: [Int!]!) { rounds(windows: $w) { wins mine { weight } } }",
            r#"{"w":[999]}"#,
        ),
    ] {
        let part = Prepared::new(text);
        let other = host.open_with(&part, values);
        let (item, _) = shown(&mut host, &part, other);
        assert!(item.followed);
    }
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // More than 16 windows is that field's failure.
    let many: Vec<u32> = (0..17).collect();
    let part = Prepared::new("query($w: [Int!]!) { rounds(windows: $w) { wins } }");
    let other = host.open_with(&part, &json!({ "w": many }).to_string());
    let item = host.shown(other);
    assert_eq!(
        part.read(&item.answer)["errors"][0]["message"],
        "at most 16 rounds in one query"
    );
}

#[test]
fn the_newest_rounds_and_what_is_closed_follow_the_chains_word_with_no_window_named() {
    // Rounds 999 and 1,000 are open; alice holds something in 999.
    let mut host = mined();
    let query = Prepared::new(
        "{ latest { window difficulty pot mine { weight } } me { rounds { window closesAt closed } } }",
    );
    let page = host.open(&query);
    let (_, data) = shown(&mut host, &query, page);
    let windows = |data: &Value| -> Vec<Value> {
        data["latest"]
            .as_array()
            .unwrap()
            .iter()
            .map(|round| round["window"].clone())
            .collect()
    };
    assert_eq!(windows(&data), vec![json!(1000), json!(999)]);
    assert_eq!(data["latest"][1]["mine"]["weight"], 20_000);
    // Round 999 takes wins through window 1,000, and the chain has said
    // nothing later: it is not said closed, and its time is the chain's.
    assert_eq!(
        data["me"]["rounds"],
        json!([{ "window": 999, "closesAt": 1001 * u64::from(WINDOW), "closed": false }])
    );
    let read = host.reads.len();

    // Somebody opens the round of window 1,001. It is the newest now,
    // said whole from the event; and a block of window 1,001 has been:
    // round 999 takes no more wins. Nothing is read, and no clock.
    host.next_block(vec![PowerPlayUi::Round {
        window: 1001,
        seed: [7; 32],
        difficulty: 9,
        program: [8; 32],
        token: TOKEN,
        pot: 3 * POT,
    }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(windows(&data), vec![json!(1001), json!(1000)]);
    assert_eq!(
        data["latest"][0],
        json!({ "window": 1001, "difficulty": 9, "pot": 3 * POT, "mine": null })
    );
    assert_eq!(data["me"]["rounds"][0]["closed"], true);
    assert_eq!(host.reads.len(), read);
}

#[test]
fn everybodys_events_change_what_is_held_and_nothing_is_read() {
    let mut host = mined();
    let query = rounds();
    let page = host.open_with(&query, r#"{"w":[1001, 1000, 999]}"#);
    let (_, before) = shown(&mut host, &query, page);
    assert_eq!(before["rounds"][0], Value::Null);
    let reads = host.reads.len();

    // A round is opened: it is there, and it is the newest.
    host.node.newest = 1001;
    host.node.rounds.insert(1001, opened(1001));
    let event = host.node.round_event(1001);
    host.next_block(vec![event]);
    let (item, data) = shown(&mut host, &query, page);
    assert_eq!(item.block, host.node.block);
    assert_eq!(data["state"]["newest"], 1001);
    assert_eq!(
        data["rounds"][0],
        json!({ "window": 1001, "pot": POT, "weight": 0, "wins": 0, "finder": "", "mine": null })
    );

    // Bob wins in 999: its totals, and what alice's weight is paid of it.
    host.node.wins("bob", 999, 80_000, 12);
    let event = host.node.total_event(999);
    host.next_block(vec![event]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(
        data["rounds"][2],
        json!({
            "window": 999, "pot": POT, "weight": 160_000, "wins": 3, "finder": "bob",
            "mine": stake(999, 20_000, 5, POT / 8),
        })
    );

    // The pot is set: a round opened from now on shares it.
    host.next_block(vec![PowerPlayUi::Pot {
        token: TOKEN,
        pot: 2 * POT,
    }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(data["state"]["pot"], 2 * POT);

    // Nothing is kept of a round: it is there no more.
    host.next_block(vec![PowerPlayUi::Gone { window: 1000 }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(data["rounds"][1], Value::Null);

    // An event that says what is held already, an event of a round that is
    // not held, and another service's event are no news.
    let again = host.node.total_event(999);
    host.next_block(vec![again, PowerPlayUi::Gone { window: 5 }]);
    let block = host.node.block + 1;
    host.update(psibase_client_plugin::host::Update {
        block,
        answer: None,
        events: vec![said_by("other", PowerPlayUi::Gone { window: 999 })],
        time: None,
    });
    assert_eq!(host.items(page).len(), 0);
    // NOTHING WAS READ for any of it.
    assert_eq!(host.reads.len(), reads, "{:?}", &host.reads[reads..]);

    // A pot in a token that was never held is another matter: the token's
    // name is the token service's, so what mining runs by is read.
    host.node.token = 9;
    host.node.pot = 55;
    host.next_block(vec![PowerPlayUi::Pot { token: 9, pot: 55 }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(
        data["state"],
        json!({ "token": 9, "label": "t9", "pot": 55, "newest": 1001 })
    );
    assert_eq!(host.reads.len(), reads + 1);
    assert!(host.reads[reads].contains(" state {") && !host.reads[reads].contains("rounds"));
}

#[test]
fn the_persons_own_events_change_what_they_hold_and_have_earned() {
    let mut host = mined();
    let query = all();
    let page = host.open_with(&query, r#"{"w":[1000, 999]}"#);
    host.shown(page);
    let reads = host.reads.len();

    // Alice wins in 1,000, where she held nothing.
    host.node.wins("alice", 1000, 30_000, 77);
    let events = vec![
        host.node.held_event("alice", 1000),
        host.node.total_event(1000),
    ];
    host.next_block(events);
    let (_, data) = shown(&mut host, &query, page);
    let won = stake(1000, 30_000, 77, POT);
    assert_eq!(data["rounds"][0]["mine"], won);
    assert_eq!(
        data["me"]["rounds"],
        json!([stake(999, 20_000, 5, POT / 4), won])
    );

    // Bob's win there: said to everybody, it halves what hers is paid.
    host.node.wins("bob", 1000, 30_000, 3);
    let events = vec![host.node.total_event(1000)];
    host.next_block(events);
    let (_, data) = shown(&mut host, &query, page);
    let halved = stake(1000, 30_000, 77, POT / 2);
    assert_eq!(data["rounds"][0]["mine"], halved);
    assert_eq!(data["me"]["rounds"][1], halved);

    // What bob holds is bob's: an event of his that reached alice's
    // plugin all the same changes nothing of hers.
    let his = host.node.held_event("bob", 1000);
    host.next_block(vec![
        his,
        PowerPlayUi::Earned {
            account: account("bob"),
            token: TOKEN,
            amount: 9,
        },
        PowerPlayUi::Paid {
            account: account("bob"),
            token: TOKEN,
            paid: 9,
        },
    ]);
    assert_eq!(host.items(page).len(), 0);

    // Round 999 is credited to her: nothing is held of it, and it is earned.
    host.node.held.get_mut("alice").unwrap().remove(&999);
    host.next_block(vec![
        PowerPlayUi::Earned {
            account: account("alice"),
            token: TOKEN,
            amount: 1_234 + POT / 4,
        },
        PowerPlayUi::Held {
            window: 999,
            account: account("alice"),
            weight: 0,
            next: 0,
            token: 0,
            pot: 0,
            total: 0,
        },
    ]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(data["rounds"][1]["mine"], Value::Null);
    assert_eq!(data["me"]["rounds"], json!([halved]));
    assert_eq!(
        (&data["me"]["token"], &data["me"]["earned"]),
        (&json!(TOKEN), &json!(1_234 + POT / 4))
    );
    // (Credited is not paid: all she was ever paid is as it was read.)
    let paid = |amount: u64| json!([{ "token": TOKEN, "amount": amount }]);
    assert_eq!(data["me"]["paid"], paid(700));
    // Paid: nothing is earned, in no token, and it is added to all she
    // was ever paid.
    host.next_block(vec![PowerPlayUi::Paid {
        account: account("alice"),
        token: TOKEN,
        paid: 700 + 1_234 + POT / 4,
    }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(
        (&data["me"]["token"], &data["me"]["earned"]),
        (&json!(0), &json!(0))
    );
    assert_eq!(data["me"]["paid"], paid(700 + 1_234 + POT / 4));
    assert_eq!(host.reads.len(), reads, "{:?}", &host.reads[reads..]);

    // Paid in more tokens than are listed: the lowest eight are held,
    // as the service lists them, and nothing is read for it.
    let query = Prepared::new("{ me { paid { token amount } } }");
    let page = host.open(&query);
    host.shown(page);
    let tokens = |data: &Value| -> Vec<u64> {
        data["me"]["paid"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["token"].as_u64().unwrap())
            .collect()
    };
    let paid_in = |token: u32| PowerPlayUi::Paid {
        account: account("alice"),
        token,
        paid: 5,
    };
    let lowest: Vec<u64> = (u64::from(TOKEN) + 1..u64::from(TOKEN) + 8).collect();
    host.next_block((TOKEN + 1..TOKEN + 9).rev().map(paid_in).collect());
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(tokens(&data), [vec![u64::from(TOKEN)], lowest].concat());
    assert_eq!(host.reads.len(), reads, "{:?}", &host.reads[reads..]);
}

#[test]
fn the_list_of_the_persons_rounds_is_the_oldest_32_and_is_read_when_one_goes_from_a_full_list() {
    let mut host = Host::start();
    for window in 900..=932 {
        host.node.rounds.insert(window, opened(window));
        host.node.wins("alice", window, 10_000, 1);
    }
    let query = me();
    let page = host.open(&query);
    let (_, data) = shown(&mut host, &query, page);
    let listed = |data: &Value| -> Vec<u64> {
        data["me"]["rounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["window"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(listed(&data), (900..=931).collect::<Vec<u64>>());
    assert_eq!(data["me"]["more"], true);
    let reads = host.reads.len();

    // A win in a round after the last of a full list is not among the oldest.
    host.node.rounds.insert(940, opened(940));
    host.node.wins("alice", 940, 10_000, 1);
    let event = host.node.held_event("alice", 940);
    host.next_block(vec![event]);
    assert_eq!(host.items(page).len(), 0);
    // A win in a round that is listed changes its row.
    host.node.wins("alice", 931, 5_000, 8);
    let event = host.node.held_event("alice", 931);
    host.next_block(vec![event]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(data["me"]["rounds"][31], stake(931, 15_000, 8, POT));
    assert_eq!(host.reads.len(), reads);

    // The oldest is credited: the next of her rounds, never held, moves
    // up, so her own is read, once.
    host.node.held.get_mut("alice").unwrap().remove(&900);
    host.next_block(vec![PowerPlayUi::Held {
        window: 900,
        account: account("alice"),
        weight: 0,
        next: 0,
        token: 0,
        pot: 0,
        total: 0,
    }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(listed(&data), (901..=932).collect::<Vec<u64>>());
    assert_eq!(host.reads.len(), reads + 1);
    assert!(host.reads[reads].contains(r#"held(account: "alice")"#));

    // From a list that is not full, nothing is read.
    let mut host = mined();
    let page = host.open(&query);
    host.shown(page);
    let reads = host.reads.len();
    host.node.held.get_mut("alice").unwrap().remove(&999);
    host.next_block(vec![PowerPlayUi::Held {
        window: 999,
        account: account("alice"),
        weight: 0,
        next: 0,
        token: 0,
        pot: 0,
        total: 0,
    }]);
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(
        (&data["me"]["rounds"], &data["me"]["more"]),
        (&json!([]), &json!(false))
    );
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn while_the_node_does_not_follow_nothing_is_read_as_time_passes() {
    let mut host = mined();
    host.hold_subscriptions = true;
    let query = rounds();
    let page = host.open_with(&query, r#"{"w":[999]}"#);
    let (item, _) = shown(&mut host, &query, page);
    // (Asked for and not yet refused counts as followed.)
    assert!(item.followed);
    // The node has no place: the answer says so, and nothing is read.
    host.end_subscription("no-place");
    let (item, _) = shown(&mut host, &query, page);
    assert!(!item.followed);
    let reads = host.reads.len();
    // The plugin subscribed again at once, and asked for no pause.
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    host.node.wins("bob", 999, 80_000, 12);
    host.clock(1_000 * WINDOW + 600);
    assert_eq!((host.items(page).len(), host.reads.len()), (0, reads));

    // A query that is opened reads what it selects.
    let other = host.open_with(&query, r#"{"w":[999]}"#);
    let (item, data) = shown(&mut host, &query, other);
    assert!(!item.followed);
    assert_eq!(data["rounds"][0]["weight"], 160_000);
    assert_eq!(host.reads.len(), reads + 2);
    // (What it read is the first query's to say too.)
    assert_eq!(
        shown(&mut host, &query, page).1["rounds"][0]["weight"],
        160_000
    );

    // The node follows again: what was held before may have missed a
    // change (here: a win in a block nobody was sent) and is read once;
    // then the events say every change.
    host.node.block += 1;
    host.node.wins("bob", 999, 40_000, 20);
    host.answer_subscription();
    host.next_block(vec![]);
    let (item, data) = shown(&mut host, &query, page);
    assert!(item.followed);
    assert_eq!(data["rounds"][0]["weight"], 200_000);
    let reads = host.reads.len();
    host.node.wins("bob", 999, 50_000, 30);
    let event = host.node.total_event(999);
    host.next_block(vec![event]);
    assert_eq!(
        shown(&mut host, &query, page).1["rounds"][0]["weight"],
        250_000
    );
    assert_eq!(host.reads.len(), reads);

    // The last query withdrawn, the subscription is let go of.
    host.withdraw(page);
    host.withdraw(other);
    host.next_block(vec![]);
    let subscriptions = host.subscriptions.len();
    host.end_subscription("lost");
    assert_eq!(host.subscriptions.len(), subscriptions);
}

#[test]
fn an_accounts_own_is_its_own() {
    let mut host = mined();
    let query = all();
    let values = r#"{"w":[999]}"#;
    let page = host.open_with(&query, values);
    host.shown(page);

    // Bob signs in at this app: nothing of alice's is his.
    host.sign_in("bob");
    let (_, data) = shown(&mut host, &query, page);
    assert_eq!(
        data["rounds"][0]["mine"],
        stake(999, 60_000, 9, POT * 3 / 4)
    );
    assert_eq!(data["me"]["account"], "bob");
    assert_eq!(
        (&data["me"]["earned"], &data["me"]["rounds"]),
        (&json!(0), &json!([stake(999, 60_000, 9, POT * 3 / 4)]))
    );
    // An event to alice that still comes is not his.
    let hers = host.node.held_event("alice", 999);
    host.next_block(vec![hers]);
    assert_eq!(host.items(page).len(), 0);

    // Nobody signed in: `me` fails, a round's `mine` is nothing, and
    // nothing of anybody's own is asked of the node.
    host.sign_in("");
    let reads = host.reads.len();
    let item = host.shown(page);
    let answer = query.read(&item.answer);
    assert_eq!(answer["errors"][0]["message"], "not-signed-in");
    assert_eq!(answer["data"]["rounds"][0]["mine"], Value::Null);
    assert_eq!(answer["data"]["rounds"][0]["weight"], 80_000);
    assert!(
        host.reads[reads..]
            .iter()
            .all(|read| !read.contains("account:")),
        "{:?}",
        &host.reads[reads..]
    );

    // The node takes the session for nobody's: `me` fails in the
    // service's words, and what anybody is told is still answered.
    let mut host = mined();
    host.node.no_session = true;
    let page = host.open_with(&query, values);
    let item = host.shown(page);
    let answer = query.read(&item.answer);
    assert_eq!(answer["errors"][0]["message"], NOT_YOURS);
    assert_eq!(answer["data"]["me"], Value::Null);
    assert_eq!(answer["data"]["rounds"][0]["mine"], Value::Null);
    assert_eq!(answer["data"]["rounds"][0]["weight"], 80_000);
}

#[test]
fn only_powerplays_own_view_is_answered() {
    let mut host = mined();
    let request = psio::to_pssz(&(me().request("{}"),));
    for (origin, from) in [("other", "other/view"), ("other", VIEW), (APP, "other")] {
        assert_eq!(
            host.call_on(origin, from, "live", request.clone()),
            Err(powerplay_client_plugin::api::NOT_YOURS.to_string()),
            "{origin} {from}"
        );
        for (method, body) in [
            ("open", psio::to_pssz(&())),
            ("submit", psio::to_pssz(&(1000u32, vec![1u64]))),
            ("collect", psio::to_pssz(&())),
        ] {
            assert_eq!(
                host.call_on(origin, from, method, body),
                Err(powerplay_client_plugin::api::NOT_YOURS.to_string()),
                "{origin} {from} {method}"
            );
        }
    }
    assert!(host.reads.is_empty() && host.submitted.is_empty() && host.subscriptions.is_empty());
}

#[test]
fn a_host_that_says_no_block_is_read_all_the_same() {
    let mut host = Host::start_with("alice", true);
    host.node.newest = 1000;
    host.node.rounds.insert(1000, opened(1000));
    host.node.wins("alice", 1000, 30_000, 77);
    let query = all();
    let page = host.open_with(&query, r#"{"w":[1000]}"#);
    let (item, data) = shown(&mut host, &query, page);
    assert_eq!(item.block, 0);
    assert_eq!(data["rounds"][0]["mine"], stake(1000, 30_000, 77, POT));
}
