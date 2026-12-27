//! The plugin's intents with a played host: what each packs and sends,
//! what shows before the chain has said it and after, and what is
//! refused before anything is sent.

mod common;

use common::*;
use powerplay_client_plugin::api;
use powerplay_core::ui::PowerPlayUi;
use serde_json::{json, Value};

const PAGE: &str = "query($w: [Int!]!) { rounds(windows: $w) { weight mine { window weight next token share sending } } me { earned rounds { window weight next share sending } collecting } }";

/// Round 1,000 open and nobody's yet; the view has it and alice's own open.
fn mining() -> (Host, Prepared, u64) {
    let mut host = Host::start();
    host.node.newest = 1000;
    host.node.rounds.insert(1000, opened(1000));
    let query = Prepared::new(PAGE);
    let page = host.open_with(&query, r#"{"w":[1000]}"#);
    host.shown(page);
    (host, query, page)
}

fn sending(window: u32, weight: u64, next: u64, share: u64, sending: u32) -> Value {
    json!({ "window": window, "weight": weight, "next": next, "token": if weight == 0 { 0 } else { TOKEN }, "share": share, "sending": sending })
}

#[test]
fn wins_sent_show_as_sent_until_the_chain_has_said_what_they_weigh() {
    let (mut host, query, page) = mining();
    let reads = host.reads.len();
    host.hold_transactions = true;
    let sent = host.intent("submit", &(1000u32, vec![5u64, 9, 40]));
    // One transaction: the service's `submit(window, nonces)`.
    assert_eq!(
        host.submitted,
        vec![vec![step("submit", &(1000u32, vec![5u64, 9, 40]))]]
    );
    // At once: three wins sent, and the next nonce is past them. Their
    // weight is the chain's to say.
    let item = host.shown(page);
    assert!(item.pending);
    let data = query.data(&item);
    assert_eq!(data["rounds"][0]["mine"], sending(1000, 0, 41, 0, 3));
    assert_eq!(
        data["me"]["rounds"],
        json!([{ "window": 1000, "weight": 0, "next": 41, "share": 0, "sending": 3 }])
    );

    // The chain applied it. The plugin has not heard what it made of it:
    // it still shows as sent.
    let block = host.applied();
    assert_eq!(host.reply(sent), Some(Ok(psio::to_pssz(&"cd".repeat(32)))));
    assert_eq!(host.items(page).len(), 0);
    // The service's events of that block say it: the wins are held.
    host.node.wins("alice", 1000, 45_000, 41);
    host.node.rounds.get_mut(&1000).unwrap().wins = 3;
    let events = vec![
        host.node.held_event("alice", 1000),
        host.node.total_event(1000),
    ];
    host.block(block, events);
    let item = host.shown(page);
    assert!(!item.pending);
    let data = query.data(&item);
    assert_eq!(data["rounds"][0]["weight"], 45_000);
    assert_eq!(data["rounds"][0]["mine"], sending(1000, 45_000, 41, POT, 0));
    // Nothing was read: the events are followed.
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn wins_whose_events_came_before_the_chains_answer_show_as_held_at_once() {
    let (mut host, query, page) = mining();
    host.hold_transactions = true;
    host.intent("submit", &(1000u32, vec![5u64]));
    host.shown(page);
    // The block's events reach the plugin before the transaction's answer.
    host.node.wins("alice", 1000, 15_000, 6);
    let events = vec![
        host.node.held_event("alice", 1000),
        host.node.total_event(1000),
    ];
    let block = host.next_block(events);
    let item = host.shown(page);
    // (Still sent: the chain has not said the transaction was applied.)
    assert!(item.pending);
    assert_eq!(
        query.data(&item)["rounds"][0]["mine"],
        sending(1000, 15_000, 6, POT, 1)
    );
    host.applied_in(block);
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(
        query.data(&item)["rounds"][0]["mine"],
        sending(1000, 15_000, 6, POT, 0)
    );

    // A second batch while the first is not yet answered: both show, and
    // the next nonce is past the later one.
    host.intent("submit", &(1000u32, vec![8u64, 11]));
    host.intent("submit", &(1000u32, vec![20u64]));
    let item = host.shown(page);
    assert_eq!(
        query.data(&item)["rounds"][0]["mine"],
        sending(1000, 15_000, 21, POT, 3)
    );
}

#[test]
fn wins_the_chain_refuses_show_no_more() {
    let (mut host, query, page) = mining();
    host.hold_transactions = true;
    let sent = host.intent("submit", &(1000u32, vec![5u64]));
    assert!(host.shown(page).pending);
    host.refused("not a win");
    assert_eq!(host.reply(sent), Some(Err("chain: not a win".to_string())));
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item)["rounds"][0]["mine"], Value::Null);
    assert_eq!(query.data(&item)["me"]["rounds"], json!([]));

    // 1 to 16 wins: anything else is refused here, and nothing is sent.
    let sent = host.submitted.len();
    let many: Vec<u64> = (1..=17).collect();
    for nonces in [vec![], many] {
        assert_eq!(
            host.does("submit", &(1000u32, nonces)),
            Err(api::NO_WINS.to_string())
        );
    }
    let sixteen: Vec<u64> = (1..=16).collect();
    host.hold_transactions = false;
    assert!(host.does("submit", &(1000u32, sixteen)).is_ok());
    assert_eq!(host.submitted.len(), sent + 1);
}

#[test]
fn while_the_node_does_not_follow_the_persons_own_is_read_once_after_their_change() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.newest = 1000;
    host.node.rounds.insert(1000, opened(1000));
    let query = Prepared::new(PAGE);
    let page = host.open_with(&query, r#"{"w":[1000]}"#);
    host.shown(page);
    host.end_subscription("no-place");
    host.shown(page);
    let reads = host.reads.len();

    host.hold_transactions = true;
    host.intent("submit", &(1000u32, vec![5u64]));
    assert!(host.shown(page).pending);
    host.node.wins("alice", 1000, 15_000, 6);
    host.applied();
    // What the open query selects was read, once, and says the win.
    let item = host.shown(page);
    assert!(!item.pending && !item.followed);
    assert_eq!(
        query.data(&item)["rounds"][0]["mine"],
        sending(1000, 15_000, 6, POT, 0)
    );
    assert_eq!(host.reads.len(), reads + 2, "{:?}", &host.reads[reads..]);
}

#[test]
fn a_round_is_opened_by_the_services_open() {
    let (mut host, _, _) = mining();
    assert!(host.does("open", &()).is_ok());
    assert_eq!(host.submitted, vec![vec![step("open", &())]]);
    // Nobody signed in sends nothing.
    host.sign_in("");
    assert_eq!(
        host.does("open", &()),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(host.submitted.len(), 1);
}

/// Alice holds 10,000 of 40,000 in each of the rounds `windows`.
fn holding(windows: std::ops::RangeInclusive<u32>) -> Host {
    let mut host = Host::start();
    for window in windows {
        host.node.rounds.insert(window, opened(window));
        host.node.wins("alice", window, 10_000, 3);
        host.node.wins("bob", window, 30_000, 3);
        host.node.newest = window;
    }
    host
}

#[test]
fn collecting_asks_the_chain_which_rounds_are_closed_and_reads_no_clock() {
    // A share of alice's in each of rounds 996 to 1,000, and 500 earned.
    // Which of the rounds take no more wins is the chain's to say.
    let mut host = holding(996..=1000);
    host.node.earned.insert("alice".into(), (TOKEN, 500));
    let query = Prepared::new(PAGE);
    let page = host.open_with(&query, r#"{"w":[]}"#);
    host.shown(page);

    host.hold_transactions = true;
    let sent = host.intent("collect", &());
    assert_eq!(host.submitted, vec![vec![step("collect", &())]]);
    let item = host.shown(page);
    assert!(item.pending);
    assert_eq!(query.data(&item)["me"]["collecting"], true);
    // Applied, and the service's events say what it judged: paid, and two rounds less.
    let block = host.applied();
    assert!(host.reply(sent).unwrap().is_ok());
    for window in [996, 997] {
        host.node.held.get_mut("alice").unwrap().remove(&window);
    }
    let gone = |window| PowerPlayUi::Held {
        window,
        account: account("alice"),
        weight: 0,
        next: 0,
        token: 0,
        pot: 0,
        total: 0,
    };
    host.block(
        block,
        vec![
            PowerPlayUi::Earned {
                account: account("alice"),
                token: TOKEN,
                amount: 500 + POT / 4,
            },
            gone(996),
            PowerPlayUi::Earned {
                account: account("alice"),
                token: TOKEN,
                amount: 500 + POT / 2,
            },
            gone(997),
            PowerPlayUi::Paid {
                account: account("alice"),
                token: TOKEN,
                paid: 500 + POT / 2,
            },
        ],
    );
    let item = host.shown(page);
    assert!(!item.pending);
    let data = query.data(&item);
    assert_eq!(
        (&data["me"]["earned"], &data["me"]["collecting"]),
        (&json!(0), &json!(false))
    );
    assert_eq!(data["me"]["rounds"].as_array().unwrap().len(), 3);

    // Whatever the device's clock says, the same one action is sent.
    host.hold_transactions = false;
    for time in [0, 1_000 * WINDOW, 2_000 * WINDOW] {
        host.clock(time);
        assert!(host.does("collect", &()).is_ok());
    }
    assert_eq!(host.submitted, vec![vec![step("collect", &())]; 4]);
}

#[test]
fn collecting_sends_nothing_where_no_share_is_held_and_nothing_is_earned() {
    let mut host = Host::start();
    assert_eq!(host.does("collect", &()), Err(api::NOTHING.to_string()));
    assert!(host.submitted.is_empty());
    // Something earned and no round: asked.
    host.node.earned.insert("alice".into(), (TOKEN, 500));
    let query = Prepared::new("{ me { earned } }");
    let page = host.open(&query);
    host.shown(page);
    host.next_block(vec![PowerPlayUi::Earned {
        account: account("alice"),
        token: TOKEN,
        amount: 500,
    }]);
    assert!(host.does("collect", &()).is_ok());
    assert_eq!(host.submitted, vec![vec![step("collect", &())]]);

    // A share in the newest round and nothing earned: asked all the
    // same (the chain says whether the round is closed).
    let mut host = holding(1000..=1000);
    assert!(host.does("collect", &()).is_ok());
    assert_eq!(host.submitted, vec![vec![step("collect", &())]]);

    // Nobody signed in sends nothing.
    host.sign_in("");
    assert_eq!(
        host.does("collect", &()),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(host.submitted.len(), 1);
}

fn win(nonce: u64) -> api::Win {
    api::Win {
        nonce,
        digest: vec![nonce as u8; 32],
    }
}

fn keep(host: &mut Host, window: u32, since: u64, wins: Vec<api::Win>) -> Result<(), String> {
    host.view("keep", psio::to_pssz(&(window, since, wins)))
        .map(|_| ())
}

fn kept(host: &mut Host) -> Result<Option<api::Waiting>, String> {
    host.view("kept", psio::to_pssz(&()))
        .map(|answer| psio::from_pssz(&answer).unwrap())
}

#[test]
fn wins_that_wait_are_kept_on_the_device_and_a_page_loaded_again_loses_none() {
    let (mut host, _, _) = mining();
    assert_eq!(kept(&mut host), Ok(None));
    let waiting = api::Waiting {
        window: 1000,
        since: 420_000_123,
        wins: vec![win(5), win(9)],
    };
    assert_eq!(
        keep(&mut host, 1000, waiting.since, waiting.wins.clone()),
        Ok(())
    );
    // Kept by the host, for the device; nothing was sent for it.
    assert_eq!(host.store.len("Waiting"), 1);
    assert!(host.submitted.is_empty());

    // THE PAGE IS LOADED AGAIN, and the plugin with it: they are there.
    let mut host = host.loaded_again();
    assert_eq!(kept(&mut host), Ok(Some(waiting.clone())));
    // One more was found: what is kept is what the view says now.
    let more = api::Waiting {
        wins: vec![win(5), win(9), win(40)],
        ..waiting.clone()
    };
    assert_eq!(keep(&mut host, 1000, more.since, more.wins.clone()), Ok(()));
    // The round takes wins through the next window: they still wait.
    host.node.rounds.insert(1001, opened(1001));
    host.node.newest = 1001;
    let mut host = host.loaded_again();
    assert_eq!(kept(&mut host), Ok(Some(more)));
    // Each account has its own, and nobody signed in has none.
    host.sign_in("bob");
    assert_eq!(kept(&mut host), Ok(None));
    assert_eq!(keep(&mut host, 1001, 7, vec![win(3)]), Ok(()));
    assert_eq!(host.store.len("Waiting"), 2);
    host.sign_in("");
    assert_eq!(
        kept(&mut host),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(
        keep(&mut host, 1001, 7, vec![win(3)]),
        Err("not-signed-in: sign in first".to_string())
    );

    // Sent, or given up: nothing waits of that round any more. (Said
    // of another round, it changes nothing.)
    host.sign_in("alice");
    assert_eq!(keep(&mut host, 999, 0, vec![]), Ok(()));
    assert!(kept(&mut host).unwrap().is_some());
    assert_eq!(keep(&mut host, 1000, 0, vec![]), Ok(()));
    assert_eq!(kept(&mut host), Ok(None));
    assert_eq!(host.store.len("Waiting"), 1);
    // Nothing of it was ever sent by the plugin itself.
    assert!(host.submitted.is_empty());
}

#[test]
fn wins_kept_of_a_round_the_chain_has_since_closed_are_dropped_and_not_handed_back() {
    let (mut host, _, _) = mining();
    assert_eq!(keep(&mut host, 1000, 1, vec![win(5), win(9)]), Ok(()));
    // The chain opens the round two windows later while the page is
    // away: round 1,000 takes no more wins.
    for window in [1001, 1002] {
        host.node.rounds.insert(window, opened(window));
    }
    host.node.newest = 1002;
    let mut host = host.loaded_again();
    assert_eq!(kept(&mut host), Ok(None));
    // Dropped, not only passed over: nothing is kept of it.
    assert_eq!(host.store.len("Waiting"), 0);
    assert!(host.submitted.is_empty());

    // The same where the page stayed open and the service said so (the
    // `Round` event): no clock is read for it, whatever the device's says.
    let (mut host, _, _) = mining();
    assert_eq!(keep(&mut host, 1000, 1, vec![win(5)]), Ok(()));
    host.clock(0);
    assert!(kept(&mut host).unwrap().is_some());
    host.clock(2_000 * WINDOW);
    assert!(kept(&mut host).unwrap().is_some());
    host.node.rounds.insert(1002, opened(1002));
    host.node.newest = 1002;
    let event = host.node.round_event(1002);
    host.next_block(vec![event]);
    assert_eq!(kept(&mut host), Ok(None));
    assert_eq!(host.store.len("Waiting"), 0);
}

#[test]
fn what_is_no_list_of_wins_is_not_kept() {
    let (mut host, _, _) = mining();
    let refused = Err(api::NOT_WINS.to_string());
    // More than a transaction carries; nonces that do not ascend; a
    // digest that is not 32 bytes.
    assert_eq!(
        keep(&mut host, 1000, 1, (1..=17).map(win).collect()),
        refused
    );
    assert_eq!(keep(&mut host, 1000, 1, vec![win(9), win(5)]), refused);
    assert_eq!(keep(&mut host, 1000, 1, vec![win(5), win(5)]), refused);
    let short = api::Win {
        nonce: 5,
        digest: vec![5; 31],
    };
    assert_eq!(keep(&mut host, 1000, 1, vec![short]), refused);
    assert_eq!(host.store.len("Waiting"), 0);
    assert_eq!(
        keep(&mut host, 1000, 1, (1..=16).map(win).collect()),
        Ok(())
    );
    // It is for PoWer Play's own view and nobody else.
    for (origin, from) in [("other", VIEW), (APP, "other")] {
        assert_eq!(
            host.call_on(origin, from, "kept", psio::to_pssz(&())),
            Err(api::NOT_YOURS.to_string())
        );
        assert_eq!(
            host.call_on(
                origin,
                from,
                "count",
                psio::to_pssz(&(1u32, 1u64, 1u64, 1u32))
            ),
            Err(api::NOT_YOURS.to_string())
        );
        assert_eq!(
            host.call_on(origin, from, "mute", psio::to_pssz(&(true,))),
            Err(api::NOT_YOURS.to_string())
        );
        assert_eq!(
            host.call_on(
                origin,
                from,
                "keep",
                psio::to_pssz(&(1000u32, 1u64, vec![win(5)]))
            ),
            Err(api::NOT_YOURS.to_string())
        );
    }
}

fn count(host: &mut Host, proofs: u32, shares: u64, points: u64, rate: u32) -> api::Counts {
    let answer = host
        .view("count", psio::to_pssz(&(proofs, shares, points, rate)))
        .unwrap();
    psio::from_pssz(&answer).unwrap()
}

#[test]
fn what_the_view_counts_is_kept_on_the_device_a_row_an_account_and_goes_on_after_a_load() {
    let (mut host, _, _) = mining();
    // Nothing yet, and asking writes nothing.
    assert_eq!(count(&mut host, 0, 0, 0, 0), api::Counts::default());
    assert_eq!(host.store.len("Counts"), 0);
    let first = api::Counts {
        proofs: 2,
        shares: 30_000,
        points: 55_000,
        rate: 1_900,
        muted: false,
    };
    assert_eq!(count(&mut host, 2, 30_000, 55_000, 1_900), first);
    // Kept by the host, for the device; nothing was sent for it.
    assert_eq!(host.store.len("Counts"), 1);
    assert!(host.submitted.is_empty());

    // THE PAGE IS LOADED AGAIN, and the plugin with it: the counts go on.
    let mut host = host.loaded_again();
    assert_eq!(count(&mut host, 0, 0, 0, 0), first);
    // Added to; a rate of 0 leaves the last one.
    let more = api::Counts {
        proofs: 3,
        shares: 30_005,
        points: 55_007,
        rate: 1_900,
        muted: false,
    };
    assert_eq!(count(&mut host, 1, 5, 7, 0), more);
    assert_eq!(count(&mut host, 0, 0, 0, 2_100).rate, 2_100);
    // A count stops at the largest number it can hold.
    let full = count(&mut host, u32::MAX, u64::MAX, u64::MAX, 0);
    assert_eq!(
        (full.proofs, full.shares, full.points, full.rate),
        (u32::MAX, u64::MAX, u64::MAX, 2_100)
    );

    // Another account on the same device has its own row.
    host.sign_in("bob");
    assert_eq!(count(&mut host, 0, 0, 0, 0), api::Counts::default());
    assert_eq!(count(&mut host, 1, 2, 3, 4).proofs, 1);
    assert_eq!(host.store.len("Counts"), 2);
}

fn mute(host: &mut Host, muted: bool) -> api::Counts {
    let answer = host.view("mute", psio::to_pssz(&(muted,))).unwrap();
    psio::from_pssz(&answer).unwrap()
}

#[test]
fn whether_the_machine_is_silent_is_kept_in_the_same_row_and_changes_no_count() {
    let (mut host, _, _) = mining();
    // Sound is on until the person says otherwise, and saying what it
    // is already writes nothing.
    assert_eq!(mute(&mut host, false), api::Counts::default());
    assert_eq!(host.store.len("Counts"), 0);
    count(&mut host, 2, 30_000, 55_000, 1_900);
    let silent = api::Counts {
        proofs: 2,
        shares: 30_000,
        points: 55_000,
        rate: 1_900,
        muted: true,
    };
    assert_eq!(mute(&mut host, true), silent);
    assert_eq!(host.store.len("Counts"), 1);
    // THE PAGE IS LOADED AGAIN: still silent, and counting leaves it so.
    let mut host = host.loaded_again();
    assert_eq!(count(&mut host, 0, 0, 0, 0), silent);
    assert!(count(&mut host, 1, 0, 0, 0).muted);
    assert!(!mute(&mut host, false).muted);
    assert!(!count(&mut host, 0, 0, 0, 0).muted);
    // It is the account's own choice: another account's is its own.
    mute(&mut host, true);
    host.sign_in("bob");
    assert!(!count(&mut host, 0, 0, 0, 0).muted);
    assert!(host.submitted.is_empty());
}

#[test]
fn only_the_broker_signs_the_plugin_in() {
    let (mut host, query, page) = mining();
    host.hold_transactions = true;
    host.intent("submit", &(1000u32, vec![5u64, 9, 40]));
    let before = query.data(&host.shown(page));
    assert_eq!(before["rounds"][0]["mine"], sending(1000, 0, 41, 0, 3));
    let reads = host.reads.len();
    // Anybody else who says "bob is signed in" is refused, and what is
    // held for alice (here what she has just sent) stays as it was. (The
    // runtime refuses it, in its one sentence, before the plugin sees it:
    // gofractally/psibase#3385.)
    let says_bob = psio::to_pssz(&("bob".to_string(), APP.to_string(), "c0ffee".to_string()));
    for (origin, from) in [("other", "other/view"), ("other", "other"), (APP, VIEW)] {
        assert_eq!(
            host.call_on(origin, from, "login", says_bob.clone()),
            Err(psibase_client_plugin::rt::LOGIN_IS_THE_HOSTS.to_string()),
            "{origin} {from}"
        );
    }
    assert_eq!(host.items(page).len(), 0);
    assert_eq!(host.reads.len(), reads);
    // The broker's own sign-in is the one that counts.
    host.sign_in("bob");
    let after = query.data(&host.shown(page));
    assert_eq!(
        (&after["rounds"][0]["mine"], &after["me"]["rounds"]),
        (&Value::Null, &json!([]))
    );
}
