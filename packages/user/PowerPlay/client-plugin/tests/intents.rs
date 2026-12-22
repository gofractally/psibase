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

fn credit(window: u32) -> Step {
    step("credit", &(window, account("alice")))
}

#[test]
fn collecting_credits_the_rounds_that_take_no_more_wins_and_pays_what_is_earned() {
    // The clock is at the first second of window 1,000: a round takes
    // wins through the window after its own, so 998 is the last closed.
    let mut host = holding(996..=1000);
    host.node.earned.insert("alice".into(), (TOKEN, 500));
    let query = Prepared::new(PAGE);
    let page = host.open_with(&query, r#"{"w":[]}"#);
    host.shown(page);

    // By the device's clock less a margin: a round the chain may still
    // read as open is left for the next time.
    host.hold_transactions = true;
    let sent = host.intent("collect", &());
    assert_eq!(
        host.submitted,
        vec![vec![credit(996), credit(997), step("claim", &())]]
    );
    let item = host.shown(page);
    assert!(item.pending);
    assert_eq!(query.data(&item)["me"]["collecting"], true);
    // Applied, and the service's events say it: paid, and two rounds less.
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
            PowerPlayUi::Earned {
                account: account("alice"),
                token: TOKEN,
                amount: 0,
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

    // The margin over, 998 is closed too.
    host.hold_transactions = false;
    host.clock(1_000 * WINDOW + api::CLOSED_MARGIN_SECONDS - 1);
    assert_eq!(host.does("collect", &()), Err(api::NOTHING.to_string()));
    host.clock(1_000 * WINDOW + api::CLOSED_MARGIN_SECONDS);
    assert!(host.does("collect", &()).is_ok());
    assert_eq!(host.submitted[1], vec![credit(998), step("claim", &())]);
}

#[test]
fn collecting_takes_the_oldest_eight_rounds_at_a_time() {
    let mut host = holding(950..=960);
    host.hold_transactions = true;
    host.intent("collect", &());
    let mut wanted: Vec<Step> = (950..=957).map(credit).collect();
    wanted.push(step("claim", &()));
    assert_eq!(host.submitted, vec![wanted]);
}

#[test]
fn collecting_claims_only_where_there_is_something_to_claim() {
    // Nothing held that is closed, nothing earned: nothing is sent.
    let mut host = holding(999..=1000);
    assert_eq!(host.does("collect", &()), Err(api::NOTHING.to_string()));
    assert!(host.submitted.is_empty());
    // Something earned and no round to credit: the claim alone.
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
    assert_eq!(host.submitted, vec![vec![step("claim", &())]]);

    // A closed round whose share rounds down to nothing, and nothing
    // earned: it is credited away, and no claim is sent with it (the
    // service's claim fails where nothing is earned).
    let mut host = Host::start();
    host.node.rounds.insert(990, opened(990));
    host.node.wins("alice", 990, 1, 3);
    host.node.wins("bob", 990, 10_000_000, 3);
    assert!(host.does("collect", &()).is_ok());
    assert_eq!(host.submitted, vec![vec![credit(990)]]);

    // What is earned in another token than a round to credit is claimed
    // first: the service keeps one amount an account, in one token.
    let mut host = holding(990..=990);
    host.node.earned.insert("alice".into(), (TOKEN + 1, 500));
    assert!(host.does("collect", &()).is_ok());
    assert_eq!(
        host.submitted,
        vec![vec![step("claim", &()), credit(990), step("claim", &())]]
    );

    // Nobody signed in sends nothing.
    host.sign_in("");
    assert_eq!(
        host.does("collect", &()),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(host.submitted.len(), 1);
}
