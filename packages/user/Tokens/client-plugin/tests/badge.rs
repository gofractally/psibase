//! THE WALLET'S BADGE (the convention of `psibase_client_plugin::badge`):
//! how many transfers wait for the signed-in account to accept them, and
//! one notice for each of the newest.
//!
//! Without a node and without a host, as `wallet.rs`: the broker's
//! messages are delivered by hand and what the plugin sends is read back.
//! Every assertion is on the value a view is handed: the answer to
//! `badge`, or what `badge_changed` carries.
//!
//! The fault each test was seen to fail with is named above it.

mod played;

use psibase_client_plugin::badge::{self, Badge, Notice};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::Connection;
use tokens_client_plugin::__dispatcher as plugin;
use tokens_core::events::{self, Audience, Event};
use tokens_core::ledger::Addr;
use tokens_core::{kind, terms};

const VIEW: &str = "tokens/view";

/// Where a press on the notice of the waiting transfer `number` goes: that
/// transfer's own place in the wallet's page (its route `waiting/:id`,
/// ui/src/lib/waiting-place.ts), the number in decimal digits.
fn place(number: u64) -> String {
    format!("/waiting/{number}")
}
const WAITS: &str = "Waiting for you to accept";

/// The time of a block, in seconds: the high half of a transfer's number.
const DAY: u64 = 1_800_000_000;

/// A transfer's number: its block's seconds, and a count within.
fn seq(seconds: u64, count: u64) -> u64 {
    (seconds << 32) | count
}

fn account(name: &str) -> u64 {
    tokens_client_plugin::logic::account_value(name).unwrap()
}

/// An event as a subscriber is sent it: the body, with the emitting service
/// written in as the node does.
fn body(event: Event) -> Vec<u8> {
    let packed = events::pack(&Audience::Public, &event);
    let (_, body) = events::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&account("tokens").to_le_bytes());
    body
}

const PSI: &str = r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;

/// The user's own balance of psi: 100.
fn own_row(user: &str) -> String {
    format!(
        r#"{{"node":{{"tokenId":1,"trustee":"{user}","beneficiary":"{user}","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,{PSI}}}}}"#
    )
}

/// A transfer of psi that waits, as the wallet's query answers its row.
fn waiting_row(from: &str, to: &str, tag: u64, units: u64) -> String {
    format!(
        r#"{{"node":{{"tokenId":1,"trustee":"{from}","beneficiary":"{to}","kind":1,"tag":"{tag}","amount":"{units}","terms":{},"orders":0,{PSI}}}}}"#,
        terms::WAITING
    )
}

/// What the plugin sent, without the runtime's own words to the host
/// (that the state changed, the liveness's wait for a silence).
fn sent() -> Vec<Envelope> {
    played::sent(plugin)
        .into_iter()
        .filter(|e| !(e.to == HOST && (e.method == "card_changed" || e.method == "sleep")))
        .collect()
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent
        .iter()
        .position(|e| e.method == method)
        .unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

/// Signs `user` in and answers the plugin up to its subscription. Returns
/// the subscription's request.
fn start_as(user: &str) -> u64 {
    broker::reset();
    played::reset();
    broker::login(plugin, user, "tokens", "c0ffee");
    // First the watch list, from the host's storage: empty.
    let range = one(sent(), "table_range");
    broker::reply(
        plugin,
        range.request,
        OK,
        psio::to_pssz(&Connection::<Vec<u8>>::default()),
    );
    // Then one subscription: the wallet query.
    one(sent(), "subscribe").request
}

/// The wallet query is answered at `block` with these rows of the user's
/// own list. Everything the plugin sent for it.
fn answer(subscription: u64, block: u32, mine: &[String]) -> Vec<Envelope> {
    let snapshot = format!(
        r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
        mine.join(","),
    );
    let update = host::Update {
        block,
        answer: Some(snapshot.into_bytes()),
        events: vec![],
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    let mut out = sent();
    // (What the senders of the transfers that already wait wrote, and the
    // tokens the user issues, are asked of the node: not to be had here,
    // and the wallet is shown without them. A badge needs neither.)
    let mut answered = 0;
    while let Some(asked) = out[answered..].iter().find(|e| e.method == "query") {
        broker::reply(
            plugin,
            asked.request,
            ERROR,
            psio::to_pssz(&"refused: not now".to_string()),
        );
        answered = out.len();
        out.extend(sent());
    }
    out
}

/// alice is signed in and holds 100 psi; nothing waits. Returns the
/// subscription's request.
fn alice_with_nothing_waiting() -> u64 {
    let subscription = start_as("alice");
    answer(subscription, 40, &[own_row("alice")]);
    subscription
}

/// A block of the subscription. Everything the plugin sent for it.
fn block(subscription: u64, block: u32, events: Vec<Event>) -> Vec<Envelope> {
    let update = host::Update {
        block,
        answer: None,
        events: events.into_iter().map(body).collect(),
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent()
}

/// `from` sends `to` `units` of psi, to be accepted: the transfer `number`
/// waits at its own address.
fn waits(from: u64, to: u64, number: u64, units: u64, memo: &str) -> Event {
    Event::Transferred {
        token: 1,
        seq: number,
        from: Addr::own(from),
        from_terms: 0,
        to: Addr::tagged(from, to, kind::WAITING, number),
        to_terms: terms::WAITING,
        amount: units,
        flags: 0,
        memo: memo.into(),
        data: vec![],
        by: from,
    }
}

/// The transfer `number` that `from` sent `to` stops waiting: its `units`
/// go to `lands` own balance, by `lands` own act (the receiver accepts;
/// the sender takes back).
fn ends(from: u64, to: u64, number: u64, units: u64, lands: u64, at: u64) -> Event {
    Event::Transferred {
        token: 1,
        seq: at,
        from: Addr::tagged(from, to, kind::WAITING, number),
        from_terms: terms::WAITING,
        to: Addr::own(lands),
        to_terms: 0,
        amount: units,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: lands,
    }
}

/// What the views were told the badge is now, each time they were told.
fn said(out: &[Envelope]) -> Vec<Badge> {
    out.iter()
        .filter(|e| e.method == badge::CHANGED)
        .map(|e| {
            assert_eq!(
                (e.to.as_str(), e.request, e.in_reply_to),
                (VIEWS, 0, None),
                "an event, to the app's views"
            );
            psio::from_pssz::<(Badge,)>(&e.body).unwrap().0
        })
        .collect()
}

/// The wallet's own view asks `badge`: the answer, or the refusal.
fn asked(request: u64) -> Result<Badge, String> {
    broker::request(plugin, VIEW, request, badge::METHOD, psio::to_pssz(&()));
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(request))
        .expect("a reply: `badge` waits for nothing");
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<Badge>(&reply.body).unwrap())
}

/// The notice of the waiting transfer `number`.
fn notice(number: u64, title: &str) -> Notice {
    Notice {
        id: number,
        title: title.to_string(),
        text: WAITS.to_string(),
        path: place(number),
        at: (number >> 32) as u32,
    }
}

fn badge_of(count: u32, notices: Vec<Notice>) -> Badge {
    Badge { count, notices }
}

/// FAULTS SEEN RED: the count is of every waiting row, also those the
/// account SENT (2 for 1); what a keeper holds for the account counted
/// (2 for 1); the count is the sum of the amounts (25000 for 1); the
/// notices oldest first; the memo in a notice's text; `at` from the
/// device's clock; every notice with one path (the list's, or the newest
/// transfer's place).
#[test]
fn the_count_is_the_transfers_that_wait_for_the_account_to_accept_each_with_a_notice_newest_first()
{
    let subscription = alice_with_nothing_waiting();
    let (alice, bob, carol, dave) = (
        account("alice"),
        account("bob"),
        account("carol"),
        account("dave"),
    );
    let (first, sent_by_her, second) = (seq(DAY + 10, 1), seq(DAY + 10, 2), seq(DAY + 70, 1));
    // In one block: bob sends alice 2.5 that waits for her; she sends carol
    // 1 that waits for carol; and dave, a keeper, holds 5 for her in an
    // escrow of his own kind (not a transfer that waits).
    let out = block(
        subscription,
        41,
        vec![
            waits(bob, alice, first, 25000, "rent for May"),
            waits(alice, carol, sent_by_her, 10000, "thanks"),
            Event::Transferred {
                token: 1,
                seq: seq(DAY + 10, 3),
                from: Addr::own(dave),
                from_terms: 0,
                to: Addr {
                    trustee: dave,
                    beneficiary: alice,
                    kind: kind::FIRST_FREE + 4,
                    tag: 0,
                },
                to_terms: terms::DEFAULT,
                amount: 50000,
                flags: 0,
                memo: "deposit".into(),
                data: vec![],
                by: dave,
            },
        ],
    );
    // ONE waits for her acceptance: a row, not an amount; not what she
    // sent; not what a keeper holds for her.
    let one_waits = badge_of(1, vec![notice(first, "bob sent you 2.5000 psi")]);
    assert_eq!(said(&out), [one_waits.clone()]);
    assert_eq!(asked(900), Ok(one_waits));

    // A minute later carol sends her a ten-thousandth: the newest first.
    let out = block(subscription, 42, vec![waits(carol, alice, second, 1, "")]);
    let two_wait = badge_of(
        2,
        vec![
            notice(second, "carol sent you 0.0001 psi"),
            notice(first, "bob sent you 2.5000 psi"),
        ],
    );
    assert_eq!(said(&out), [two_wait.clone()]);
    assert_eq!(asked(901), Ok(two_wait.clone()));
    // EACH NOTICE LEADS TO ITS OWN TRANSFER: a place inside the wallet's
    // own address, by the form's rule, and no two the same.
    assert_eq!(
        two_wait
            .notices
            .iter()
            .map(|n| n.path.as_str())
            .collect::<Vec<_>>(),
        [
            format!("/waiting/{second}").as_str(),
            format!("/waiting/{first}").as_str()
        ]
    );
    for notice in &two_wait.notices {
        assert!(badge::path_allowed(&notice.path), "{}", notice.path);
    }
    // (The times are the blocks' own, from the transfers' numbers.)
    assert_eq!(
        two_wait.notices.iter().map(|n| n.at).collect::<Vec<_>>(),
        [(DAY + 70) as u32, (DAY + 10) as u32]
    );
}

/// FAULTS SEEN RED: every waiting transfer a notice (ten of them); the
/// notices oldest first.
#[test]
fn at_most_eight_notices_are_said_the_newest_and_the_count_is_of_all_that_wait() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob) = (account("alice"), account("bob"));
    let number = |i: u64| seq(DAY + i, i);
    let out = block(
        subscription,
        41,
        (1..=10)
            .map(|i| waits(bob, alice, number(i), i * 10000, ""))
            .collect(),
    );
    let told = said(&out);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].count, 10);
    assert_eq!(badge::NOTICES_MAX, 8);
    assert_eq!(
        told[0].notices,
        (3..=10)
            .rev()
            .map(|i| notice(number(i), &format!("bob sent you {i}.0000 psi")))
            .collect::<Vec<_>>()
    );
}

/// FAULTS SEEN RED: `badge_changed` raised whenever the tables were
/// brought to a block (not through the keeper, which says a difference
/// only); what she SENT counted as well.
#[test]
fn badge_changed_is_said_only_when_the_badge_is_another() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
    let number = seq(DAY + 10, 1);
    let out = block(subscription, 41, vec![waits(bob, alice, number, 25000, "")]);
    assert_eq!(
        said(&out),
        [badge_of(1, vec![notice(number, "bob sent you 2.5000 psi")])]
    );

    // A block with nothing of hers.
    let out = block(subscription, 42, vec![]);
    assert!(out.iter().any(|e| e.method == "synced"), "{out:?}");
    assert_eq!(said(&out), []);
    // A payment that lands at once: her balance is another, her badge is not.
    let out = block(
        subscription,
        43,
        vec![Event::Transferred {
            token: 1,
            seq: seq(DAY + 30, 1),
            from: Addr::own(bob),
            from_terms: 0,
            to: Addr::own(alice),
            to_terms: 0,
            amount: 10000,
            flags: 0,
            memo: "hi".into(),
            data: vec![],
            by: bob,
        }],
    );
    assert!(out.iter().any(|e| e.method == "balance_changed"), "{out:?}");
    assert_eq!(said(&out), []);
    // What SHE sends and carol has not accepted: the list of what waits is
    // another (`escrow_changed`), what waits for HER is not.
    let out = block(
        subscription,
        44,
        vec![waits(alice, carol, seq(DAY + 40, 1), 10000, "")],
    );
    assert!(out.iter().any(|e| e.method == "escrow_changed"), "{out:?}");
    assert_eq!(said(&out), []);
}

/// FAULTS SEEN RED: the badge said only when a waiting row was written
/// (not when one went); said only when the count is greater than it was;
/// the badge made from the rows as they were before the block.
#[test]
fn a_transfer_that_stops_waiting_leaves_the_badge_and_the_views_are_told() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
    let (from_bob, from_carol) = (seq(DAY + 10, 1), seq(DAY + 10, 2));
    let out = block(
        subscription,
        41,
        vec![
            waits(bob, alice, from_bob, 25000, ""),
            waits(carol, alice, from_carol, 70000, ""),
        ],
    );
    assert_eq!(said(&out).last().map(|b| b.count), Some(2));

    // She accepts carol's: bob's is left.
    let out = block(
        subscription,
        42,
        vec![ends(
            carol,
            alice,
            from_carol,
            70000,
            alice,
            seq(DAY + 20, 1),
        )],
    );
    let bobs = badge_of(1, vec![notice(from_bob, "bob sent you 2.5000 psi")]);
    assert_eq!(said(&out), [bobs.clone()]);
    assert_eq!(asked(900), Ok(bobs));

    // Bob takes his back: nothing waits for her.
    let out = block(
        subscription,
        43,
        vec![ends(bob, alice, from_bob, 25000, bob, seq(DAY + 30, 1))],
    );
    assert_eq!(said(&out), [Badge::default()]);
    assert_eq!(asked(901), Ok(Badge::default()));
}

/// FAULTS SEEN RED: the badge held is said as the badge of whoever is
/// signed in NOW (`host::user()` when it is said, not the account the
/// wallet was read for); `badge_changed` raised past the keeper.
#[test]
fn after_another_account_signs_in_the_first_accounts_badge_is_neither_answered_nor_said() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob) = (account("alice"), account("bob"));
    let number = seq(DAY + 10, 1);
    let out = block(subscription, 41, vec![waits(bob, alice, number, 25000, "")]);
    assert_eq!(said(&out).last().map(|b| b.count), Some(1));

    // carol signs in on the same plugin: what it holds is still what it
    // read for alice.
    broker::login(plugin, "carol", "tokens", "c0ffee");
    assert_eq!(said(&sent()), []);
    assert_eq!(
        asked(900),
        Err("badge: the account this badge is of is not the one signed in".to_string())
    );
    // And alice's subscription still brings her blocks: another waits for
    // her. carol's views are not told alice's badge.
    let out = block(
        subscription,
        42,
        vec![waits(bob, alice, seq(DAY + 20, 1), 10000, "")],
    );
    assert!(out.iter().any(|e| e.method == "escrow_changed"), "{out:?}");
    assert_eq!(said(&out), []);
    assert_eq!(
        asked(901),
        Err("badge: the account this badge is of is not the one signed in".to_string())
    );
}

/// FAULTS SEEN RED: `badge` waits for the wallet's first answer (no
/// reply); the badge made from the rows as they were before the step
/// (what already waited when the wallet was read is not in it).
#[test]
fn before_the_wallet_is_read_the_badge_is_empty_and_what_already_waited_is_said_when_it_is_read() {
    let subscription = start_as("alice");
    // Nothing is read yet: the plugin knows of nothing that waits.
    assert_eq!(asked(900), Ok(Badge::default()));

    let number = seq(DAY + 10, 1);
    let out = answer(
        subscription,
        40,
        &[own_row("alice"), waiting_row("bob", "alice", number, 25000)],
    );
    let waited = badge_of(1, vec![notice(number, "bob sent you 2.5000 psi")]);
    assert_eq!(said(&out), [waited.clone()]);
    assert_eq!(asked(901), Ok(waited));
}

/// FAULT SEEN RED: a badge said for nobody (the guard on an empty account
/// taken away).
#[test]
fn with_nobody_signed_in_no_badge_is_said_and_the_answer_is_empty() {
    let subscription = start_as("");
    let update = host::Update {
        block: 40,
        answer: Some(br#"{"data":{"tokens":[]}}"#.to_vec()),
        events: vec![],
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    let out = sent();
    assert!(out.iter().any(|e| e.method == "synced"), "{out:?}");
    assert_eq!(said(&out), []);
    assert_eq!(asked(900), Ok(Badge::default()));
}

/// A name the chain's coder hashes (`long_names.rs` checks that it does).
const HASHED: &str = "tkbznonku";

/// FAULTS SEEN RED: the sender written as the row holds it (the `#` text
/// of a hashed account's number); the senders' spellings not asked of the
/// host with the tokens' issuers' (a transfer that already waited when
/// the wallet was read comes with no event that names its sender).
#[test]
fn a_sender_whose_name_is_hashed_is_written_by_its_spelling() {
    let subscription = start_as("alice");
    let sender = played::register(HASHED).to_string();
    assert!(sender.starts_with('#'), "{sender}");
    let number = seq(DAY + 10, 1);
    // The row holds the sender as the text of its number.
    let out = answer(
        subscription,
        40,
        &[
            own_row("alice"),
            waiting_row(&sender, "alice", number, 25000),
        ],
    );
    assert_eq!(
        said(&out),
        [badge_of(
            1,
            vec![notice(number, &format!("{HASHED} sent you 2.5000 psi"))]
        )]
    );
}

/// FAULT SEEN RED: a frozen transfer said to wait for her to accept it.
#[test]
fn a_transfer_the_issuer_froze_still_counts_and_says_that_it_is_frozen() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob) = (account("alice"), account("bob"));
    let number = seq(DAY + 10, 1);
    block(subscription, 41, vec![waits(bob, alice, number, 25000, "")]);
    let out = block(
        subscription,
        42,
        vec![Event::OrdersSet {
            token: 1,
            addr: Addr::tagged(bob, alice, kind::WAITING, number),
            terms: terms::WAITING,
            orders: tokens_core::orders::FROZEN,
        }],
    );
    assert_eq!(
        said(&out),
        [badge_of(
            1,
            vec![Notice {
                text: "Frozen by the token's issuer".to_string(),
                ..notice(number, "bob sent you 2.5000 psi")
            }]
        )]
    );
}

/// WHAT A PAGE IS HANDED, kept for the page's own test against the
/// library's stand-in for Home (ui/src/lib/badge-home.test.ts): the answer
/// to `badge` while two transfers wait, and what `badge_changed` carries
/// when a third arrives, each as the supervisor writes a plugin's value for
/// a page (I-JSON: a 64-bit number past 2^53 - 1 as its digits in text).
/// The file is held to what the plugin says now; `PSIO_WRITE_FIXTURES=1`
/// writes it again.
///
/// FAULT SEEN RED: every notice with the path of the newest transfer (the
/// file is then not what the plugin says).
#[test]
fn what_a_page_is_handed_of_the_badge_is_kept_for_the_pages_test() {
    let subscription = alice_with_nothing_waiting();
    let (alice, bob, carol, dave) = (
        account("alice"),
        account("bob"),
        account("carol"),
        account("dave"),
    );
    let (first, second, third) = (seq(DAY + 10, 1), seq(DAY + 70, 1), seq(DAY + 130, 4));
    block(
        subscription,
        41,
        vec![
            waits(bob, alice, first, 25000, "rent for May"),
            waits(carol, alice, second, 1, ""),
        ],
    );
    let answer = asked(900).unwrap();
    let out = block(
        subscription,
        42,
        vec![waits(dave, alice, third, 120000, "")],
    );
    let changed = said(&out);
    assert_eq!(changed.len(), 1, "{changed:?}");
    let text = format!(
        "{{\"account\":\"alice\",\"answer\":{},\"changed\":{{\"badge\":{}}}}}\n",
        psio::json::encode::<psio::IJson, Badge>(&answer),
        psio::json::encode::<psio::IJson, Badge>(&changed[0]),
    );
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/fixtures/badge.json");
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(file, &text).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(file)
            .expect("ui/src/fixtures/badge.json (PSIO_WRITE_FIXTURES=1 writes it)"),
        text,
        "what a page is handed of the badge changed: write the file again and run the page's tests"
    );
    // (What the file holds, said once more here: the page's test reads it.)
    assert_eq!((answer.count, changed[0].count), (2, 3));
    for notice in answer.notices.iter().chain(&changed[0].notices) {
        assert_eq!(notice.path, place(notice.id));
        assert!(badge::path_allowed(&notice.path), "{}", notice.path);
    }
}
