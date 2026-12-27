//! The plugin's live queries (`live(query)`): a prepared query answered
//! from what the plugin holds, read from the node once and kept by what
//! the service says as it happens; the person's own change at once
//! (marked pending), then the chain's word. That nothing is read after an
//! event, that what moved is added once, who may open one. No node and no
//! broker: a host is played here.
#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{entry_row, request_row, said, said_by, tie_row, whole, Host, Naming, Prepared};
use favor_core::ui::FavorUi;
use favor_core::Unit;
use psibase::AccountNumber;
use psibase_client_plugin::failure;
use serde_json::{json, Value};

const USD: u16 = 840;
const TIES: &str = "{ ties { rows { peer unit shownToYou shownByYou youExtend theyExtend canFlowToYou canFlowToThem pending } more } }";
const SETTINGS: &str = "{ settings { requestOnly routingReady pending } }";
const REQUESTS: &str = "{ requests { rows { name unit amount from secret pending } more } }";
const NOT_FOLLOWED: &str = "{ notFollowed { kind text } }";
const TIE: &str = "query($peer: String!, $unit: Int!) { tie(peer: $peer, unit: $unit) { peer unit shownToYou shownByYou youExtend theyExtend pending } }";
const HISTORY: &str = "query($first: Int) { history(first: $first) { rows { id kind peer amount from to earned memo pending } more } }";

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

fn extended(by: &str, to: &str, by_limit: u64, to_limit: u64, balance: i64) -> FavorUi {
    FavorUi::Extended {
        by: account(by),
        to: account(to),
        unit: Unit(USD),
        by_limit,
        by_fee_ppm: 0,
        by_forwarding: true,
        to_limit,
        to_fee_ppm: 0,
        to_forwarding: true,
        balance,
    }
}

/// `account`'s part of a favor: it reached it from `from`, who also
/// recorded it.
fn recorded(id: u64, from: &str, received: u64, request: Option<[u8; 32]>) -> FavorUi {
    FavorUi::Recorded {
        account: account("alice"),
        id,
        unit: Unit(USD),
        time: 1_800_000_000,
        from: Some(account(from)),
        received,
        to: None,
        sent: 0,
        payer: Some(account(from)),
        payee: None,
        note: psio::pssz::BoundedString("lunch".to_string()),
        request,
    }
}

fn rows(query: &Prepared, answer: &[u8], field: &str) -> Vec<Value> {
    let read = query.read(answer);
    read["data"][field]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{read}"))
        .clone()
}

#[test]
fn the_ties_are_read_once_and_then_follow_what_the_service_says() {
    let mut host = Host::start();
    // Alice has shown bob 30, extends him 500, and he extends her 200.
    // Her newest entry is her 6th.
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    host.node.entry = 6;
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    let item = host.item(page);
    assert_eq!((item.block, item.pending, item.followed), (40, false, true));
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert_eq!(
        (row["peer"].as_str(), row["unit"].as_u64()),
        (Some("bob"), Some(840))
    );
    assert_eq!(
        (whole(&row["shownByYou"]), whole(&row["shownToYou"])),
        (30, 0)
    );
    assert_eq!(
        (whole(&row["canFlowToYou"]), whole(&row["canFlowToThem"])),
        (230, 470)
    );
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);

    // Bob extends more: the tie whole, as the service says it. Nothing is read.
    host.block(41, vec![said(extended("bob", "alice", 900, 500, -30))]);
    let item = host.item(page);
    assert_eq!(item.block, 41);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert_eq!(
        (whole(&row["theyExtend"]), whole(&row["shownByYou"])),
        (900, 30)
    );
    assert_eq!(whole(&row["canFlowToYou"]), 930);

    // A favor bob recorded: what moved is added, once.
    host.block(42, vec![said(recorded(7, "bob", 20, None))]);
    let row = &rows(&ties, &host.item(page).answer, "ties")[0];
    assert_eq!(whole(&row["shownByYou"]), 50);
    // Two in one block are both added.
    host.block(
        43,
        vec![
            said(recorded(8, "bob", 1, None)),
            said(recorded(9, "bob", 2, None)),
        ],
    );
    let row = &rows(&ties, &host.item(page).answer, "ties")[0];
    assert_eq!(whole(&row["shownByYou"]), 53);

    // What moved across a tie that is not held is dropped; another
    // service's event is not this one's; neither is answered or read for.
    host.block(44, vec![said(recorded(10, "carol", 5, None))]);
    host.block(
        45,
        vec![said_by("tokens", extended("bob", "alice", 1, 1, 0))],
    );
    assert!(host.items(page).is_empty());

    // The same from a second page: from what is held.
    let second = host.open(ties.request("{}"));
    let row = &rows(&ties, &host.item(second).answer, "ties")[0];
    assert_eq!(whole(&row["shownByYou"]), 53);
    // A tie somebody begins: held from the event alone.
    host.block(46, vec![said(extended("carol", "alice", 77, 0, 0))]);
    let all = rows(&ties, &host.item(page).answer, "ties");
    assert_eq!(all.len(), 2);
    // (By unit and then by the account's number, as the service lists them.)
    let carol = all
        .iter()
        .find(|row| row["peer"].as_str() == Some("carol"))
        .unwrap();
    assert_eq!(whole(&carol["theyExtend"]), 77);
    // ONE read of the node in all of it, one subscription, no pause.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
}

#[test]
fn what_the_person_does_shows_at_once_and_is_replaced_by_the_chains_word() {
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    host.node.entry = 11;
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.hold_transactions = true;
    let extend = |host: &mut Host, amount: u64| {
        host.view(
            "extend",
            psio::to_pssz(&("bob".to_string(), USD, amount, 0u32, true)),
        )
    };

    // Refused: what was held shows again.
    let call = extend(&mut host, 700);
    let item = host.item(page);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(item.pending && row["pending"] == json!(true));
    assert_eq!(
        (whole(&row["youExtend"]), whole(&row["canFlowToThem"])),
        (700, 670)
    );
    host.refused("favor: Amount too large");
    let item = host.item(page);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!(whole(&row["youExtend"]), 500);
    assert!(host.reply(call).unwrap().is_err());

    // Applied: it stays as it shows until the chain's own word of it, and
    // nothing is read to be sure.
    let call = extend(&mut host, 700);
    assert!(host.item(page).pending);
    host.applied();
    assert!(host.reply(call).unwrap().is_ok());
    assert!(host.items(page).is_empty());
    host.block(42, vec![said(extended("alice", "bob", 700, 200, 30))]);
    let item = host.item(page);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!(
        (whole(&row["youExtend"]), whole(&row["shownByYou"])),
        (700, 30)
    );

    // A favor returned: the tie and a first entry of the history, pending.
    let history = Prepared::new(HISTORY);
    let entries = host.open(history.request("{}"));
    host.item(entries);
    host.view(
        "record_return",
        psio::to_pssz(&("bob".to_string(), USD, 10u64, [7u8; 16])),
    );
    let row = &rows(&ties, &host.item(page).answer, "ties")[0];
    assert_eq!(
        (whole(&row["shownByYou"]), &row["pending"]),
        (20, &json!(true))
    );
    let entry = &rows(&history, &host.item(entries).answer, "history")[0];
    assert_eq!(
        (entry["kind"].as_u64(), entry["peer"].as_str()),
        (Some(4), Some("bob"))
    );
    assert_eq!(
        (
            whole(&entry["id"]),
            whole(&entry["amount"]),
            &entry["pending"]
        ),
        (0, 10, &json!(true))
    );
    // Its event comes BEFORE the host says it was applied: added once.
    host.block(
        43,
        vec![said(FavorUi::Returned {
            account: account("alice"),
            id: 12,
            unit: Unit(USD),
            time: 1_800_000_000,
            by: account("bob"),
            to: account("alice"),
            amount: 10,
        })],
    );
    host.applied();
    let row = &rows(&ties, &host.item(page).answer, "ties")[0];
    assert_eq!(
        (whole(&row["shownByYou"]), &row["pending"]),
        (20, &json!(false))
    );
    let all = rows(&history, &host.item(entries).answer, "history");
    assert_eq!(all.len(), 1);
    assert_eq!(
        (whole(&all[0]["id"]), &all[0]["pending"]),
        (12, &json!(false))
    );
    // The node was read once for the ties and once for the history.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

#[test]
fn not_followed_it_is_read_once_after_the_persons_own_change_and_says_so() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    let settings = Prepared::new(SETTINGS);
    let page = host.open(settings.request("{}"));
    let item = host.item(page);
    assert_eq!(
        settings.read(&item.answer)["data"]["settings"],
        json!({"requestOnly": false, "routingReady": false, "pending": false})
    );
    // The node has no place: the answer says it is not followed. The
    // plugin subscribes again at once and pauses for nothing.
    host.end_subscription("no-place");
    let item = host.item(page);
    assert!(!item.followed);
    assert_eq!(
        (host.subscriptions.len(), host.pauses, host.reads.len()),
        (2, 0, 1)
    );
    // The person's own change: read once when the chain applied it.
    host.node.request_only = true;
    let call = host.view("set_receiving", psio::to_pssz(&(true,)));
    assert!(host.reply(call).unwrap().is_ok());
    let item = host.items(page).pop().unwrap();
    assert_eq!(
        settings.read(&item.answer)["data"]["settings"],
        json!({"requestOnly": true, "routingReady": false, "pending": false})
    );
    assert!(!item.followed && !item.pending);
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

#[test]
fn a_request_made_here_shows_with_its_secret_and_follows_the_chain() {
    let mut host = Host::start();
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert!(rows(&requests, &host.item(page).answer, "requests").is_empty());
    host.hold_transactions = true;
    let call = host.view(
        "create_request",
        psio::to_pssz(&(USD, 150u64, 3600u32, "bob".to_string())),
    );
    let item = host.item(page);
    let row = rows(&requests, &item.answer, "requests").remove(0);
    assert!(item.pending && row["pending"] == json!(true));
    assert_eq!(
        (whole(&row["amount"]), row["from"].as_str()),
        (150, Some("bob"))
    );
    // Bytes are bytes in an answer: a list of numbers, never hex digits.
    let bytes = |value: &Value| -> Vec<u8> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| byte.as_u64().unwrap() as u8)
            .collect()
    };
    let secret: [u8; 32] = bytes(&row["secret"]).try_into().unwrap();
    let name: [u8; 32] = bytes(&row["name"]).try_into().unwrap();
    // Its name is the service's: the SHA-256 of the secret's 32 bytes.
    assert_eq!(name, favor::crypto::secret_hash(&secret));
    host.applied();
    assert!(host.reply(call).unwrap().is_ok());
    host.block(
        42,
        vec![said(FavorUi::Asked {
            account: account("alice"),
            request: name,
            unit: Unit(USD),
            amount: 150,
            expires_at: 1_800_003_600,
            payer: Some(account("bob")),
        })],
    );
    let item = host.item(page);
    let row = rows(&requests, &item.answer, "requests").remove(0);
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!(bytes(&row["secret"]), secret);
    // A favor recorded against it uses it up: the chain deleted it, and
    // it is listed no more (what is left of it is the favor's entry).
    host.block(43, vec![said(recorded(7, "bob", 150, Some(name)))]);
    assert!(rows(&requests, &host.item(page).answer, "requests").is_empty());
    // Read once for the requests, and once for the chain's time when the
    // request was made.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

/// A request withdrawn here is listed no more AT ONCE (the answer says
/// something is pending); if the chain refuses it is there again; when
/// the chain says it was withdrawn it is gone for good. Nothing is read.
#[test]
fn a_request_withdrawn_here_is_listed_no_more_and_is_back_if_the_chain_refuses() {
    let mut host = Host::start();
    let name = [9u8; 32];
    host.node
        .requests
        .push(request_row(&name, 150, common::T + 3600));
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    let item = host.item(page);
    assert_eq!(rows(&requests, &item.answer, "requests").len(), 1);
    assert!(!item.pending);
    host.hold_transactions = true;
    let call = host.view("revoke_request", psio::to_pssz(&(name,)));
    let item = host.item(page);
    assert!(item.pending);
    assert!(rows(&requests, &item.answer, "requests").is_empty());
    // The chain refuses: it is listed again, as it was.
    host.refused("chain: favor: Payment request not found");
    assert!(host.reply(call).unwrap().is_err());
    let item = host.item(page);
    assert!(!item.pending);
    assert_eq!(rows(&requests, &item.answer, "requests").len(), 1);
    // Again, and the chain says it was withdrawn: gone, and not pending.
    let call = host.view("revoke_request", psio::to_pssz(&(name,)));
    assert!(host.item(page).pending);
    host.block(
        41,
        vec![said(FavorUi::Withdrawn {
            account: account("alice"),
            request: name,
        })],
    );
    let item = host.item(page);
    assert!(!item.pending);
    assert!(rows(&requests, &item.answer, "requests").is_empty());
    host.applied();
    assert!(host.reply(call).unwrap().is_ok());
    assert!(host.items(page).is_empty(), "it was said already");
    // Somebody else's withdrawal of a request of that name is not this
    // account's: nothing here changes by it.
    host.block(
        43,
        vec![said(FavorUi::Withdrawn {
            account: account("bob"),
            request: name,
        })],
    );
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
}

#[test]
fn the_history_is_the_newest_first_and_deeper_when_more_is_asked() {
    let mut host = Host::start();
    host.node.history = (1..=60).map(|id| entry_row(id, "bob", id)).collect();
    let history = Prepared::new(HISTORY);
    let page = host.open(history.request("{}"));
    let read = history.read(&host.item(page).answer);
    let all = read["data"]["history"]["rows"].as_array().unwrap();
    assert_eq!(
        (all.len(), &read["data"]["history"]["more"]),
        (50, &json!(true))
    );
    assert_eq!((whole(&all[0]["id"]), whole(&all[49]["id"])), (60, 11));
    assert_eq!(
        (all[0]["kind"].as_u64(), all[0]["to"].as_str()),
        (Some(1), Some("bob"))
    );
    assert_eq!(host.reads.len(), 1);
    // A new one is put first, from its event.
    host.block(41, vec![said(recorded(61, "carol", 5, None))]);
    let read = history.read(&host.item(page).answer);
    let newest = &read["data"]["history"]["rows"][0];
    assert_eq!(
        (whole(&newest["id"]), newest["kind"].as_u64()),
        (61, Some(2))
    );
    assert_eq!(
        (newest["peer"].as_str(), newest["memo"].as_str()),
        (Some("carol"), Some("lunch"))
    );
    // More is asked for: the older page is read, once.
    let deep = host.open(history.request(r#"{"first": 100}"#));
    let read = history.read(&host.item(deep).answer);
    let all = read["data"]["history"]["rows"].as_array().unwrap();
    assert_eq!(
        (all.len(), &read["data"]["history"]["more"]),
        (61, &json!(false))
    );
    assert_eq!(whole(&all[60]["id"]), 1);
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

#[test]
fn a_hashed_account_is_called_what_the_node_or_the_host_says() {
    let (known, unknown) = ("abcdefghijklmnopqrstuvwx", "zyxwvutsrqponmlkjihgfedc");
    assert!(account(known).is_hashed() && account(unknown).is_hashed());
    let mut host = Host::start();
    host.names
        .insert(account(unknown).value, unknown.to_string());
    host.node.ties.push(tie_row(known, USD, 0, 5, 5));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    // The node said the name with the tie: the host is not asked.
    let all = rows(&ties, &host.item(page).answer, "ties");
    assert_eq!(all[0]["peer"].as_str(), Some(known));
    assert!(host.named.is_empty());
    // An account an event names by its number: the host is asked, once.
    host.block(41, vec![said(extended(unknown, "alice", 9, 0, 0))]);
    let all = rows(&ties, &host.items(page).pop().unwrap().answer, "ties");
    assert!(
        all.iter().any(|row| row["peer"].as_str() == Some(unknown)),
        "{all:?}"
    );
    host.block(42, vec![said(extended(unknown, "alice", 10, 0, 0))]);
    host.items(page);
    assert_eq!(host.named, vec![vec![account(unknown).value]]);
}

#[test]
fn only_favors_own_view_is_answered_and_nobody_signed_in_is_told_so() {
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    // Another app's view, and another app's plugin on Favor's page.
    for (origin, from) in [("evil", "evil/view"), ("favor", "evil")] {
        let asked = host.send(origin, from, "live", psio::to_pssz(&(ties.request("{}"),)));
        assert!(host.reply(asked).unwrap().is_err());
        assert!(host.items(asked).is_empty());
    }
    assert!(host.reads.is_empty() && host.subscriptions.is_empty());
    // Nobody signed in: each field says so, and nothing is read.
    let mut host = Host::start_as("");
    let page = host.open(ties.request("{}"));
    let read = ties.read(&host.item(page).answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert!(read.to_string().contains("not-signed-in"), "{read}");
    assert!(host.reads.is_empty());
}

/// What a failed field of an answer says: the answer's first error.
fn refusal(read: &Value) -> String {
    read["errors"][0]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("no field failed: {read}"))
        .to_string()
}

/// Fault caught: when following begins the plugin reads what is stale in
/// a task of its own and drops that read's failure. NOTHING READS THERE:
/// what is stale is marked and announced, each open query reads what it
/// selects when it is evaluated, and a read the node refuses is that
/// query's own answer. The query stays open, and answers when the node does.
#[test]
fn a_read_the_node_refuses_is_the_open_querys_own_answer_and_it_answers_when_the_node_does() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    assert_eq!(rows(&ties, &host.item(page).answer, "ties").len(), 1);
    assert_eq!(host.reads.len(), 1);
    // Following begins at a later block than the ties were read at: they
    // may have missed a change. The node refuses to be read just then.
    host.node.block = 45;
    host.failing.push((
        "people".to_string(),
        failure("host", "the node could not be read"),
    ));
    host.follow();
    let item = host.item(page);
    let read = ties.read(&item.answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert_eq!(refusal(&read), "the node could not be read");
    assert!(item.followed);
    // ONE read was refused: the open query's own. Nothing else read.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // Announced again while the node still refuses: asked once more by
    // the query, and the same answer is not said twice.
    host.block(46, vec![said(extended("bob", "alice", 800, 500, -30))]);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 3, "{:?}", host.reads);
    // The node answers again, and something is announced: the query answers.
    host.failing.clear();
    host.node.ties[0] = tie_row("bob", USD, 30, 500, 900);
    host.node.block = 47;
    host.block(47, vec![said(extended("bob", "alice", 900, 500, -30))]);
    let item = host.item(page);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert_eq!(whole(&row["theyExtend"]), 900);
    assert_eq!(host.reads.len(), 4, "{:?}", host.reads);
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
}

/// Fault caught: why a subscription ended is dropped. It is kept (the
/// failure's kind and its text, as the host said it) and said with every
/// answer for as long as the events are not followed: one of the four
/// kinds a subscription is documented to end with, any other failure, and
/// an end the host gave no reason for, all the same way. None while the
/// events are followed.
#[test]
fn why_the_events_are_not_followed_is_kept_and_said_until_they_are_followed_again() {
    let mut host = Host::start();
    let why = Prepared::new(NOT_FOLLOWED);
    let page = host.open(why.request("{}"));
    let item = host.item(page);
    assert!(item.followed);
    assert!(why.read(&item.answer)["data"]["notFollowed"].is_null());
    host.hold_subscriptions = true;
    for (kind, said_kind, said_text) in [
        ("lost", "lost", "as the host says it"),
        ("too-slow", "too-slow", "as the host says it"),
        ("reset", "reset", "as the host says it"),
        ("no-place", "no-place", "as the host says it"),
        // A failure of another kind.
        ("not-signed-in", "not-signed-in", "as the host says it"),
        // One of no kind the library knows: it is the plugin's kind, and
        // its words are all of what was said.
        (
            "a-kind-of-tomorrow",
            "plugin",
            "a-kind-of-tomorrow: as the host says it",
        ),
    ] {
        host.end_subscription(kind);
        let item = host.item(page);
        assert!(!item.followed, "{kind}");
        assert_eq!(
            why.read(&item.answer)["data"]["notFollowed"],
            json!({"kind": said_kind, "text": said_text}),
            "{kind}"
        );
        // The next subscription is followed: nothing is said any more.
        host.follow();
        let item = host.item(page);
        assert!(item.followed, "{kind}");
        assert!(
            why.read(&item.answer)["data"]["notFollowed"].is_null(),
            "{kind}"
        );
    }
    // An end the host gave no reason for is said too, in the plugin's words.
    host.end_subscription_unsaid();
    let item = host.item(page);
    assert!(!item.followed);
    let said = &why.read(&item.answer)["data"]["notFollowed"];
    assert_eq!(said["kind"], json!(""));
    assert!(!said["text"].as_str().unwrap().is_empty(), "{said}");
    // (One subscription at a time, each made at once, and no pause.)
    assert_eq!((host.subscriptions.len(), host.pauses), (8, 0));
}

/// Fault caught: any failure of the host's naming of accounts leaves the
/// number's text as the account's name, for good. Only a host WITHOUT the
/// call does; any other failure is the query's, nothing is kept, and an
/// empty name is no name.
#[test]
fn what_a_hashed_account_is_called_is_the_hosts_to_say_and_its_failure_is_the_querys() {
    let (one, other) = ("abcdefghijklmnopqrstuvwx", "zyxwvutsrqponmlkjihgfedc");
    let peers = |ties: &Prepared, answer: &[u8]| -> Vec<String> {
        rows(ties, answer, "ties")
            .iter()
            .map(|row| row["peer"].as_str().unwrap().to_string())
            .collect()
    };
    let ties = Prepared::new(TIES);

    // The host could not read the node: the query's failure.
    let mut host = Host::start();
    host.names.insert(account(one).value, one.to_string());
    host.naming = Naming::Fails(failure("host", "the accounts could not be read"));
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.block(41, vec![said(extended(one, "alice", 9, 0, 0))]);
    let read = ties.read(&host.item(page).answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert_eq!(refusal(&read), "the accounts could not be read");
    // Nothing was kept of it: the host answers now, is asked again, and
    // the account is called what it says.
    host.naming = Naming::Answers;
    host.block(42, vec![said(extended(one, "alice", 10, 0, 0))]);
    assert_eq!(peers(&ties, &host.item(page).answer), [one]);
    assert_eq!(host.named.len(), 2, "{:?}", host.named);

    // An empty name in the host's answer is no name: the query's failure,
    // and nothing of that answer is kept (the other account's either).
    let mut host = Host::start();
    host.names.insert(account(one).value, one.to_string());
    host.names.insert(account(other).value, String::new());
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.block(
        41,
        vec![
            said(extended(one, "alice", 9, 0, 0)),
            said(extended(other, "alice", 9, 0, 0)),
        ],
    );
    let read = ties.read(&host.item(page).answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert!(refusal(&read).contains("no name"), "{read}");
    host.names.insert(account(other).value, other.to_string());
    host.block(42, vec![said(extended(one, "alice", 10, 0, 0))]);
    let mut called = peers(&ties, &host.item(page).answer);
    called.sort();
    assert_eq!(called, [one, other]);
    assert_eq!(host.named.len(), 2, "{:?}", host.named);
    assert_eq!(host.named[1].len(), 2, "both are asked about again");

    // A host WITHOUT the call: the text of the number is all there is,
    // and it is not asked again.
    let mut host = Host::start();
    host.naming = Naming::NoSuchCall;
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.block(41, vec![said(extended(one, "alice", 9, 0, 0))]);
    let text = psibase_client_plugin::names::AccountNumber::new(account(one).value).text();
    assert!(text.starts_with('#'), "{text}");
    assert_eq!(
        peers(&ties, &host.items(page).pop().unwrap().answer),
        [text]
    );
    host.block(42, vec![said(extended(one, "alice", 10, 0, 0))]);
    host.items(page);
    assert_eq!(host.named.len(), 1, "{:?}", host.named);
}

/// Fault caught: after the service refused a quote, a FAILED read of the
/// settings is taken for "there is no way". It is that read's own failure.
#[test]
fn a_refused_quote_whose_settings_cannot_be_read_fails_with_that_reads_own_failure() {
    let mut host = Host::start();
    host.refusing.push((
        "quote(".to_string(),
        "Could not record this favor as previewed; request a fresh preview".to_string(),
    ));
    let ask = |host: &mut Host| {
        let call = host.view(
            "quote",
            psio::to_pssz(&("bob".to_string(), USD, 100u64, None::<[u8; 32]>)),
        );
        host.reply(call).unwrap().unwrap_err()
    };
    // The network is not set up: said so. Set up: no way was found.
    assert_eq!(ask(&mut host), favor_client_plugin::words::NOT_READY);
    host.node.ready = true;
    assert_eq!(
        ask(&mut host),
        favor_client_plugin::words::no_way("bob", false)
    );
    // The settings cannot be read: which of the two it is is not known,
    // and neither is said.
    host.failing.push((
        "settings".to_string(),
        failure("host", "the node could not be read"),
    ));
    assert_eq!(
        ask(&mut host),
        failure("host", "the node could not be read")
    );
}

/// Fault caught: a row whose account is no account's name is left out of
/// the list it came in (a tie), or held as if it named nobody (a request's
/// `from`, an entry's `from` and `to`). It is the failure of the read that
/// brought it, and says what could not be read.
#[test]
fn a_row_that_names_no_account_fails_the_read_that_brought_it() {
    let no_name = "Not An Account";
    // A tie.
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    host.node.ties.push(tie_row(no_name, USD, 0, 5, 5));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    let read = ties.read(&host.item(page).answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert!(
        refusal(&read).contains("people") && refusal(&read).contains(no_name),
        "{read}"
    );
    // A request: one for nobody in particular names none and is listed;
    // one whose `from` is no account's name is not held as one of those.
    let mut host = Host::start();
    host.node
        .requests
        .push(request_row(&[8u8; 32], 150, common::T + 3600));
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    let all = rows(&requests, &host.item(page).answer, "requests");
    assert_eq!(all[0]["from"].as_str(), Some(""));
    let mut host = Host::start();
    let mut row = request_row(&[9u8; 32], 150, common::T + 3600);
    row["from"] = json!(no_name);
    host.node.requests.push(row);
    let page = host.open(requests.request("{}"));
    let read = requests.read(&host.item(page).answer);
    assert!(read["data"]["requests"].is_null(), "{read}");
    assert!(
        refusal(&read).contains("requests") && refusal(&read).contains(no_name),
        "{read}"
    );
    // An entry of the history.
    let mut host = Host::start();
    let mut row = entry_row(1, "bob", 5);
    row["to"] = json!(no_name);
    host.node.history.push(row);
    let history = Prepared::new(HISTORY);
    let page = host.open(history.request("{}"));
    let read = history.read(&host.item(page).answer);
    assert!(read["data"]["history"].is_null(), "{read}");
    assert!(
        refusal(&read).contains("history") && refusal(&read).contains(no_name),
        "{read}"
    );
}

/// Fault caught: an answer of the node that the host did not stamp with
/// its block is held all the same, as of no block, and the events of
/// blocks it already had are added on top of it (a favor counted twice).
/// Such an answer is a failure that says so, and NOTHING OF IT IS HELD.
#[test]
fn an_answer_the_host_did_not_stamp_fails_and_nothing_of_it_is_held() {
    let mut host = Host::start();
    // Block 41: bob recorded a favor of 20 that alice showed him. The
    // node has it: alice has shown bob 50.
    host.node.block = 41;
    host.node.ties.push(tie_row("bob", USD, 50, 500, 200));
    host.node.entry = 7;
    host.unstamped = true;
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    let read = ties.read(&host.item(page).answer);
    assert!(read["data"]["ties"].is_null(), "{read}");
    assert_eq!(refusal(&read), favor_client_plugin::picture::UNSTAMPED);
    // (Asked twice: when the query was opened, and once more when the
    // service's events began to be followed, which is a change the query
    // that failed is evaluated again at. The host said no block either
    // time: the same failure, said once.)
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // The event of that favor comes after the answer that already had
    // it. Nothing is held for it to be added to: nothing is said, and
    // nothing is read.
    host.block(41, vec![said(recorded(7, "bob", 20, None))]);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // The host says the block again: a query that is opened reads, and
    // the one that failed is answered with it. Once: 50, not 70.
    host.unstamped = false;
    let second = host.open(ties.request("{}"));
    for query in [page, second] {
        let row = &rows(&ties, &host.item(query).answer, "ties")[0];
        assert_eq!(whole(&row["shownByYou"]), 50);
    }
    // That block's event again, late: the answer of block 41 has it.
    host.block(41, vec![said(recorded(7, "bob", 20, None))]);
    assert!(host.items(page).is_empty() && host.items(second).is_empty());
    // The next block's is added, once.
    host.block(42, vec![said(recorded(8, "bob", 1, None))]);
    let row = &rows(&ties, &host.item(page).answer, "ties")[0];
    assert_eq!(whole(&row["shownByYou"]), 51);
    // One more read in all: the one whose answer is held.
    assert_eq!(host.reads.len(), 3, "{:?}", host.reads);
    // The calls that give a page with its block fail the same way.
    host.unstamped = true;
    let call = host.view(
        "people",
        psio::to_pssz(&(psibase_client_plugin::Page::first(5),)),
    );
    assert_eq!(
        host.reply(call).unwrap().unwrap_err(),
        favor_client_plugin::picture::UNSTAMPED
    );
}

/// Fault caught: where the host does not say which block a transaction
/// was applied in, a block is guessed (the last there can be while events
/// are followed, the first while they are not). None is guessed: the
/// change is done with, and what it shows in is read, once, by the
/// queries that select it.
#[test]
fn a_change_applied_in_a_block_the_host_did_not_say_is_read_and_no_block_is_guessed() {
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.unstamped_applied = true;
    host.hold_transactions = true;
    let call = host.view(
        "extend",
        psio::to_pssz(&("bob".to_string(), USD, 700u64, 0u32, true)),
    );
    assert!(host.item(page).pending);
    // The chain applies it (block 41), and the host says no block.
    host.node.ties[0] = tie_row("bob", USD, 30, 700, 200);
    host.applied();
    assert!(host.reply(call).unwrap().is_ok());
    let item = host.item(page);
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!(whole(&row["youExtend"]), 700);
    assert_eq!((item.block, host.reads.len()), (41, 2));
    // Its event comes: of a block the read had. Nothing changes by it,
    // and nothing is read.
    host.block(41, vec![said(extended("alice", "bob", 700, 200, 30))]);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

/// The same while a read of the part is on its way: what that read
/// brings may be from before the change. It is not taken for the chain's
/// word of the change: the part is read once more.
#[test]
fn a_change_applied_while_its_part_is_being_read_is_read_once_more() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    host.item(page);
    host.unstamped_applied = true;
    host.hold_transactions = true;
    host.view(
        "extend",
        psio::to_pssz(&("bob".to_string(), USD, 700u64, 0u32, true)),
    );
    assert!(host.item(page).pending);
    // A second query is opened while events are not followed: it reads
    // what it selects, and the node's answer (of block 40) is on its way.
    host.hold_reads = true;
    let second = host.open(ties.request("{}"));
    assert_eq!(host.reads.len(), 2);
    // Meanwhile the chain applies the change, in a block nobody says.
    host.node.ties[0] = tie_row("bob", USD, 30, 700, 200);
    host.applied();
    // The answer from before arrives: it is not what is said. The part
    // is read once more, and both queries say the chain's word.
    host.answer_reads();
    assert_eq!(host.reads.len(), 3, "{:?}", host.reads);
    assert!(host.items(page).is_empty() && host.items(second).is_empty());
    host.answer_reads();
    for query in [page, second] {
        let item = host.items(query).pop().expect("an answer");
        let row = &rows(&ties, &item.answer, "ties")[0];
        assert!(!item.pending, "{row}");
        assert_eq!((whole(&row["youExtend"]), item.block), (700, 41));
    }
    assert_eq!(host.reads.len(), 3, "{:?}", host.reads);
}

/// The person's own change whose outcome nobody said (no reply came: the
/// chain may have applied it all the same), while the service's events
/// are not followed, so that no event will say. No outcome is guessed:
/// the change shows no more, and what it shows in is read once, by the
/// queries that select it. A refusal that says nothing was applied reads
/// nothing.
#[test]
fn a_change_whose_outcome_nobody_said_is_read_for_while_the_events_are_not_followed() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    // (The subscription is not answered: no event of the service comes.)
    host.item(page);
    host.hold_transactions = true;
    let extend = |host: &mut Host, amount: u64| {
        host.view(
            "extend",
            psio::to_pssz(&("bob".to_string(), USD, amount, 0u32, true)),
        )
    };
    let call = extend(&mut host, 700);
    assert!(host.item(page).pending);
    // The chain applied it (block 41), and no reply came.
    host.node.block = 41;
    host.node.ties[0] = tie_row("bob", USD, 30, 700, 200);
    host.refused(&failure("unknown-outcome", "no reply came"));
    assert!(host.reply(call).unwrap().is_err());
    let item = host.items(page).pop().expect("an answer");
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!((whole(&row["youExtend"]), item.block), (700, 41));
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // The chain REFUSED the next: nothing was applied, what was held
    // shows again, and nothing is read for it.
    let call = extend(&mut host, 900);
    assert!(host.item(page).pending);
    host.refused(&failure("chain", "favor: Amount too large"));
    assert!(host.reply(call).unwrap().is_err());
    let item = host.items(page).pop().expect("an answer");
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert!(!item.pending && row["pending"] == json!(false));
    assert_eq!(whole(&row["youExtend"]), 700);
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

/// A read that was on its way when the service's events began to be
/// followed, and is answered as of a block BEFORE the subscription's
/// answer. What was said between the two is in neither: the events come
/// from the block after the subscription's answer. So that read is not
/// taken for what is so now: the node is asked once more, and the query
/// answers that.
#[test]
fn a_read_of_before_the_subscriptions_block_is_made_again_once_the_events_are_followed() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.hold_reads = true;
    // As of block 40 bob extends alice 200.
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let page = host.open(ties.request("{}"));
    // The query's read (of block 40) is on its way, and the subscription.
    assert_eq!(host.reads.len(), 1);
    assert!(host.items(page).is_empty());
    // Block 41: bob extends her 900. The subscription is answered as of
    // block 41, so that block's `Extended` is not sent: the events come
    // from block 42 on.
    host.node.block = 41;
    host.node.ties[0] = tie_row("bob", USD, 30, 500, 900);
    host.follow();
    // The read of block 40 arrives. It is from before the subscription's
    // block: the node is asked once more, and that is what is answered.
    host.hold_reads = false;
    host.answer_reads();
    let item = host.items(page).pop().expect("an answer");
    let row = &rows(&ties, &item.answer, "ties")[0];
    assert_eq!(
        (whole(&row["theyExtend"]), item.block, item.followed),
        (900, 41, true)
    );
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

/// The names of `count` accounts, in the order the played node lists
/// their ties.
fn many(count: usize) -> Vec<String> {
    let letter = |n: usize| char::from(b'a' + (n % 26) as u8);
    (0..count)
        .map(|n| format!("t{}{}{}", letter(n / 676), letter(n / 26), letter(n)))
        .collect()
}

/// Fault caught: the account has more ties than the plugin holds, and
/// `tie(peer, unit)` answers null for a real tie that is beyond those
/// held. Such a tie is asked of the node by its key, once, and is then
/// kept by the service's events like the others; that there is no such
/// tie is held too, and not asked again each time the query is answered.
#[test]
fn a_tie_beyond_the_ties_held_is_asked_for_by_itself_and_follows_the_events() {
    let mut host = Host::start();
    let names = many(520);
    for name in &names {
        host.node.ties.push(tie_row(name, USD, 0, 100, 100));
    }
    // One beyond the 500 that are held: alice has shown it 30. Her
    // newest entry is her 6th.
    let far = names[510].as_str();
    host.node.ties[510] = tie_row(far, USD, 30, 500, 200);
    host.node.entry = 6;
    let tie = Prepared::new(TIE);
    let asked = |peer: &str| tie.request(&json!({"peer": peer, "unit": USD}).to_string());
    let page = host.open(asked(far));
    let item = host.item(page);
    let row = &tie.read(&item.answer)["data"]["tie"];
    assert_eq!(row["peer"].as_str(), Some(far), "{row}");
    assert_eq!(
        (whole(&row["shownByYou"]), whole(&row["youExtend"])),
        (30, 500)
    );
    assert_eq!((item.block, item.followed), (40, true));
    // The ties, ten pages of them, and then that ONE tie by its key.
    assert_eq!(host.reads.len(), 11, "{:?}", host.reads);
    assert!(
        host.reads[10].contains(&format!("tie(peer: \"{far}\", unit: 840)")),
        "{}",
        host.reads[10]
    );
    // One that is among those held is answered from them: nothing is asked.
    let near = host.open(asked(&names[3]));
    let row = &tie.read(&host.item(near).answer)["data"]["tie"];
    assert_eq!(whole(&row["youExtend"]), 100);
    assert_eq!(host.reads.len(), 11);

    // The service says the far tie whole: it replaces what is held of it.
    host.block(42, vec![said(extended(far, "alice", 900, 500, -30))]);
    let item = host.item(page);
    let row = &tie.read(&item.answer)["data"]["tie"];
    assert_eq!(
        (whole(&row["theyExtend"]), whole(&row["shownByYou"])),
        (900, 30)
    );
    assert_eq!(item.block, 42);
    // What moves over it is added, once.
    host.node.entry = 7;
    host.block(43, vec![said(recorded(7, far, 20, None))]);
    let row = &tie.read(&host.item(page).answer)["data"]["tie"];
    assert_eq!(whole(&row["shownByYou"]), 50);
    // NOTHING WAS READ for either.
    assert_eq!(host.reads.len(), 11, "{:?}", host.reads);

    // A key the node has no tie for: null, after one read.
    let none = host.open(asked("nobody"));
    assert!(tie.read(&host.item(none).answer)["data"]["tie"].is_null());
    assert_eq!(host.reads.len(), 12, "{:?}", host.reads);
    // The query is evaluated again (another tie changed, and the answer
    // is as of that block now): the node is not asked again.
    host.node.entry = 8;
    host.block(44, vec![said(recorded(8, far, 1, None))]);
    assert_eq!(
        whole(&tie.read(&host.item(page).answer)["data"]["tie"]["shownByYou"]),
        51
    );
    let item = host.item(none);
    assert!(tie.read(&item.answer)["data"]["tie"].is_null() && item.block == 44);
    // Asked by a second query: from what is held, which is that there is none.
    let again = host.open(asked("nobody"));
    assert!(tie.read(&host.item(again).answer)["data"]["tie"].is_null());
    assert_eq!(host.reads.len(), 12, "{:?}", host.reads);
    // Until an event for that key says otherwise: the tie begins.
    host.block(45, vec![said(extended("nobody", "alice", 77, 0, 0))]);
    for query in [none, again] {
        let row = &tie.read(&host.item(query).answer)["data"]["tie"];
        assert_eq!(whole(&row["theyExtend"]), 77, "{row}");
    }
    assert_eq!(host.reads.len(), 12, "{:?}", host.reads);

    // A new following: what is held may have missed a change, the single
    // ties like the rest. The ties are read again (ten pages), and each
    // single tie that is asked about is asked of the node again, once.
    host.node.ties[510] = tie_row(far, USD, 75, 500, 900);
    host.node.ties.push(tie_row("nobody", USD, 0, 0, 77));
    host.node.block = 50;
    host.end_subscription("lost");
    let row = &tie.read(&host.items(page).pop().unwrap().answer)["data"]["tie"];
    assert_eq!(whole(&row["shownByYou"]), 75);
    assert_eq!(host.reads.len(), 12 + 10 + 2, "{:?}", &host.reads[12..]);
}

/// Fault caught: a tie is held as "the node said there is none", a favor
/// moves over it (the tie began meanwhile, and that event was not heard),
/// the single tie is marked as to be asked again, and nobody is told: the
/// query went on answering null. That is a change: the query is evaluated
/// again, and asks the node.
#[test]
fn a_favor_over_a_tie_held_as_none_has_the_node_asked_again() {
    let mut host = Host::start();
    for name in &many(520) {
        host.node.ties.push(tie_row(name, USD, 0, 100, 100));
    }
    let tie = Prepared::new(TIE);
    let none = host.open(tie.request(&json!({"peer": "nobody", "unit": USD}).to_string()));
    assert!(tie.read(&host.item(none).answer)["data"]["tie"].is_null());
    assert_eq!(host.reads.len(), 11, "{:?}", host.reads);
    // The tie is there now, and bob's favor of 20 moved over it. Only
    // the favor's event is heard.
    host.node.ties.push(tie_row("nobody", USD, 20, 0, 77));
    host.node.entry = 1;
    host.block(42, vec![said(recorded(1, "nobody", 20, None))]);
    let row = &tie.read(&host.item(none).answer)["data"]["tie"];
    assert_eq!(
        (whole(&row["shownByYou"]), whole(&row["theyExtend"])),
        (20, 77),
        "{row}"
    );
    assert_eq!(host.reads.len(), 12, "{:?}", host.reads);
}

/// The single ties held are bounded: more than the bound of them asked
/// for, the one asked about least recently is let go of, and is asked of
/// the node again when it is next asked about. A query that asks for more
/// at once than are held fails, with words.
#[test]
fn the_single_ties_held_are_bounded_and_the_least_recently_asked_is_let_go_of() {
    let mut host = Host::start();
    let names = many(600);
    for name in &names {
        host.node.ties.push(tie_row(name, USD, 0, 100, 100));
    }
    let tie = Prepared::new(TIE);
    let asked = |peer: &str| tie.request(&json!({"peer": peer, "unit": USD}).to_string());
    // 64 of those beyond the ties held, each asked for once.
    for name in &names[500..564] {
        let page = host.open(asked(name));
        let row = &tie.read(&host.item(page).answer)["data"]["tie"];
        assert_eq!(row["peer"].as_str(), Some(name.as_str()));
        host.withdraw(page);
    }
    assert_eq!(host.reads.len(), 10 + 64);
    // The first of them again: held, not asked.
    let page = host.open(asked(&names[500]));
    host.item(page);
    host.withdraw(page);
    assert_eq!(host.reads.len(), 10 + 64);
    // A 65th: the one asked about least recently (the second) is let go
    // of. The first, asked about since, is still held; the second is
    // asked of the node again.
    let page = host.open(asked(&names[564]));
    host.item(page);
    host.withdraw(page);
    assert_eq!(host.reads.len(), 10 + 65);
    let page = host.open(asked(&names[500]));
    host.item(page);
    host.withdraw(page);
    assert_eq!(host.reads.len(), 10 + 65);
    let page = host.open(asked(&names[501]));
    host.item(page);
    assert_eq!(host.reads.len(), 10 + 66, "{:?}", &host.reads[10..]);
}

/// The answer of the requests says THE CHAIN'S OWN TIME it is as of: the
/// time of the node's answer the requests were read from, asked in the
/// same query. A view says "ran out" by it; no clock of the device is
/// asked, and nothing is read for it.
#[test]
fn the_requests_answer_says_the_chains_time_it_was_read_at() {
    const AS_OF: &str = "{ requests { chainTime rows { name expiresAt } more } }";
    let mut host = Host::start();
    host.hold_subscriptions = true;
    let name = [9u8; 32];
    host.node
        .requests
        .push(request_row(&name, 150, common::T + 3600));
    // The device's clock is nowhere near the chain's time.
    psibase_client_plugin::rt::testing::set_now(1_000);
    let requests = Prepared::new(AS_OF);
    let page = host.open(requests.request("{}"));
    let read = requests.read(&host.item(page).answer);
    assert_eq!(
        whole(&read["data"]["requests"]["chainTime"]),
        u64::from(common::T),
        "{read}"
    );
    // One read: the requests with the chain's time, in one answer.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    assert!(host.reads[0].contains("requests(") && host.reads[0].contains("serverTime"));
    // The chain's time moves on. Nothing is read because it did, and what
    // is held says the time it was read at.
    host.node.time = common::T + 7200;
    let second = host.open(requests.request("{}"));
    // (Not followed: a query that is opened reads what it selects. Its
    // answer, and the first query's, are as of the chain's time then.)
    for query in [second, page] {
        let read = requests.read(&host.item(query).answer);
        assert_eq!(
            whole(&read["data"]["requests"]["chainTime"]),
            u64::from(common::T) + 7200,
            "{read}"
        );
    }
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

/// Fault caught: when another account signs in, its fresh picture carried
/// the status and the block of the subscription made as the account
/// before, and its answers said "followed" while the node sent the other
/// account's events. Nothing of the following is carried: the old
/// subscription is let go of, one is made as the account now, and until
/// the node sends that one's events the answers say NOT FOLLOWED, and why.
#[test]
fn another_account_signs_in_and_is_not_followed_until_its_own_subscription_is() {
    const SEEN: &str = "{ ties { rows { peer theyExtend } more } notFollowed { kind text } }";
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let seen = Prepared::new(SEEN);
    let page = host.open(seen.request("{}"));
    let item = host.item(page);
    assert!(item.followed);
    let read = seen.read(&item.answer);
    assert_eq!(read["data"]["ties"]["rows"][0]["peer"], json!("bob"));
    assert!(read["data"]["notFollowed"].is_null(), "{read}");
    assert_eq!(host.subscriptions.len(), 1);

    // Carol signs in. What the node holds for her is another tie. The
    // subscription the plugin makes as her is not answered yet.
    host.hold_subscriptions = true;
    host.node.ties = vec![tie_row("dan", USD, 0, 100, 100)];
    host.signs_in("carol");
    // A query she opens: her ties, read from the node; NOT FOLLOWED, and why.
    let hers = host.open(seen.request("{}"));
    let item = host.item(hers);
    let read = seen.read(&item.answer);
    assert_eq!(
        read["data"]["ties"]["rows"][0]["peer"],
        json!("dan"),
        "{read}"
    );
    assert!(!item.followed, "the subscription there was is alice's");
    assert_eq!(
        read["data"]["notFollowed"],
        json!({"kind": "", "text": favor_client_plugin::picture::ANOTHER_ACCOUNT})
    );
    // The subscription made as alice was let go of, and one was made as carol.
    assert_eq!(host.let_go, [host.subscriptions[0]]);
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    // The query that was open is answered again, as carol, and says the same.
    let item = host.items(page).pop().expect("an answer as carol");
    let read = seen.read(&item.answer);
    assert_eq!(
        read["data"]["ties"]["rows"][0]["peer"],
        json!("dan"),
        "{read}"
    );
    assert!(!item.followed);
    // Her ties were read once, by whichever query asked first.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);

    // The node answers her subscription and sends its events: followed.
    host.follow();
    for query in [page, hers] {
        let item = host.items(query).pop().expect("followed is said");
        assert!(item.followed);
        assert!(seen.read(&item.answer)["data"]["notFollowed"].is_null());
    }
    // An event of hers is folded, and nothing is read.
    host.block(42, vec![said(extended("dan", "carol", 900, 100, 0))]);
    for query in [page, hers] {
        let read = seen.read(&host.item(query).answer);
        assert_eq!(whole(&read["data"]["ties"]["rows"][0]["theyExtend"]), 900);
    }
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert_eq!(host.subscriptions.len(), 2);
}

/// WHAT MOVED IS ADDED BY THE ACCOUNT'S OWN ENTRY NUMBER. The ties and the
/// history are read with the number of the account's newest entry in the
/// same answer. One event of each kind that carries an entry's number, in
/// a row: each is folded, and NOTHING IS READ. The same events sent again
/// change nothing. A gap (an entry whose event never came) folds nothing:
/// the ties and the history are read.
///
/// Fault caught: what moved was guarded by its block alone, so an event
/// given twice was added twice, and a missed one was never noticed.
#[test]
fn one_event_of_each_kind_in_a_row_is_folded_once_with_no_read_and_a_gap_is_read() {
    const BOTH: &str =
        "{ ties { rows { peer shownByYou } more } history(first: 20) { rows { id kind } more } }";
    let mut host = Host::start();
    host.node.ties.push(tie_row("bob", USD, 0, 500, 200));
    host.node.history = (1..=4).map(|id| entry_row(id, "bob", id)).collect();
    let both = Prepared::new(BOTH);
    let page = host.open(both.request("{}"));
    host.item(page);
    // One read: the ties and the history, with the newest entry's number.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    assert!(host.reads[0].contains("newestEntry"), "{}", host.reads[0]);
    let seen = |answer: &[u8]| -> (u64, Vec<u64>) {
        let read = both.read(answer);
        assert!(read["errors"].is_null(), "{read}");
        (
            whole(&read["data"]["ties"]["rows"][0]["shownByYou"]),
            read["data"]["history"]["rows"]
                .as_array()
                .unwrap_or_else(|| panic!("{read}"))
                .iter()
                .map(|row| whole(&row["id"]))
                .collect(),
        )
    };
    // Her 5th entry: a favor bob recorded (40). Her 6th: an invite's
    // favor (it moves no tie). Her 7th: bob returned 15. One block.
    let events = || {
        vec![
            said(recorded(5, "bob", 40, None)),
            said(FavorUi::Invited {
                account: account("alice"),
                id: 6,
                unit: Unit(USD),
                time: 1_800_000_000,
                newcomer: account("carol"),
                inviter: account("alice"),
                amount: 200,
            }),
            said(FavorUi::Returned {
                account: account("alice"),
                id: 7,
                unit: Unit(USD),
                time: 1_800_000_000,
                by: account("bob"),
                to: account("alice"),
                amount: 15,
            }),
        ]
    };
    host.block(42, events());
    assert_eq!(
        seen(&host.item(page).answer),
        (25, vec![7, 6, 5, 4, 3, 2, 1])
    );
    // The same three again, as that block's and as a later block's:
    // nothing changes, nothing is said, nothing is read.
    host.block(42, events());
    host.block(43, events());
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);

    // Her 9th entry's event, and the 8th's never came. The node has both
    // (bob recorded 2 and then 1). Nothing of the 9th is added to what is
    // held: the ties and the history are read, once, and say the node's.
    host.node.ties[0] = tie_row("bob", USD, 28, 500, 200);
    host.node.history = (1..=9).map(|id| entry_row(id, "bob", id)).collect();
    host.node.block = 44;
    host.block(44, vec![said(recorded(9, "bob", 1, None))]);
    assert_eq!(
        seen(&host.item(page).answer),
        (28, vec![9, 8, 7, 6, 5, 4, 3, 2, 1])
    );
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    // And from there on by the number again.
    host.block(45, vec![said(recorded(10, "bob", 2, None))]);
    assert_eq!(seen(&host.item(page).answer).0, 30);
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
}

fn asked(request: [u8; 32]) -> FavorUi {
    FavorUi::Asked {
        account: account("alice"),
        request,
        unit: Unit(USD),
        amount: 150,
        expires_at: 1_800_003_600,
        payer: None,
    }
}

/// The names of the requests an answer lists, each by its first byte.
fn listed(query: &Prepared, answer: &[u8]) -> Vec<u8> {
    rows(query, answer, "requests")
        .iter()
        .map(|row| row["name"][0].as_u64().expect("a byte") as u8)
        .collect()
}

/// Fault caught (by reading, at 4610a28dd6): the subscription ends with
/// the kind `reset` (the chain switched forks: the host's word for it,
/// `Supervisor/ui/src/host/events.ts`), and what was read and heard on the
/// branch the chain left stayed. The ties, read at block 100 with nothing
/// heard since, were taken for current when the next subscription was
/// answered at block 98 on the other branch; and a read of the requests
/// on that branch was refused as older than the block 102 heard before.
/// After `reset` everything held is read again, whatever block the chain
/// is at now, and its events are folded from there.
#[test]
fn after_the_chain_went_another_way_what_was_held_is_read_again_at_whatever_block() {
    let mut host = Host::start();
    host.node.block = 100;
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    host.node
        .requests
        .push(request_row(&[1u8; 32], 150, common::T + 3600));
    let ties = Prepared::new(TIES);
    let people = host.open(ties.request("{}"));
    let extends = |answer: &[u8]| whole(&rows(&ties, answer, "ties")[0]["theyExtend"]);
    assert_eq!(extends(&host.item(people).answer), 200);
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert_eq!(listed(&requests, &host.item(page).answer), [1]);
    // Block 102, on a branch the chain then leaves: another is asked for.
    // (Nothing is heard of the ties after their read at block 100.)
    host.block(102, vec![said(asked([2u8; 32]))]);
    assert_eq!(listed(&requests, &host.item(page).answer), [1, 2]);
    assert!(host.items(people).is_empty());
    let read = host.reads.len();

    // The chain goes another way from block 98 on, where bob extends
    // more and no request is listed. The host ends the subscription for
    // it; the next one is answered at block 98.
    host.node.block = 98;
    host.node.ties[0] = tie_row("bob", USD, 30, 500, 900);
    host.node.requests.clear();
    host.end_subscription("reset");
    // The ties are read again, though they were read at a later block
    // than this answer and nothing was heard of them since.
    let item = host.items(people).pop().expect("the ties again");
    assert!(item.followed && item.block <= 99, "{}", item.block);
    assert_eq!(extends(&item.answer), 900);
    // The requests are read again, at an earlier block than was heard.
    let item = host.items(page).pop().expect("an answer");
    assert_eq!(listed(&requests, &item.answer), [0u8; 0]);
    assert!(item.followed && item.block <= 99, "{}", item.block);
    // (One read for each of the two queries.)
    assert_eq!(host.reads.len(), read + 2, "{:?}", &host.reads[read..]);
    // Its block 100 is folded: an earlier block than the 102 heard before.
    host.block(100, vec![said(asked([3u8; 32]))]);
    assert_eq!(listed(&requests, &host.item(page).answer), [3]);
    assert_eq!(host.reads.len(), read + 2, "{:?}", &host.reads[read..]);
}

/// Fault caught (by reading, at 44df4e73fa): the chain can go another way
/// while NO subscription is there to be told so, and what was held over
/// that time was kept when the next subscription was answered at the
/// block it had been read at, or an earlier one, with nothing heard
/// since. Here the ties are read at block 100, the connection is lost,
/// and the node's next answer is as of block 100 of another branch, on
/// which bob extends more. What was held when the subscription ended is
/// read when the events are followed again; until then it is said as it
/// is, not followed, and nothing is read.
#[test]
fn what_was_held_when_the_connection_was_lost_is_read_when_the_events_are_followed_again() {
    let mut host = Host::start();
    host.node.block = 100;
    host.node.ties.push(tie_row("bob", USD, 30, 500, 200));
    let ties = Prepared::new(TIES);
    let people = host.open(ties.request("{}"));
    let extends = |answer: &[u8]| whole(&rows(&ties, answer, "ties")[0]["theyExtend"]);
    assert_eq!(extends(&host.item(people).answer), 200);
    let read = host.reads.len();

    host.hold_subscriptions = true;
    host.end_subscription("lost");
    let item = host.items(people).pop().expect("not followed is said");
    assert!(!item.followed);
    assert_eq!(extends(&item.answer), 200);
    assert_eq!(host.reads.len(), read, "{:?}", &host.reads[read..]);

    host.node.ties[0] = tie_row("bob", USD, 30, 500, 900);
    host.follow();
    let item = host.items(people).pop().expect("followed again");
    assert!(item.followed);
    assert_eq!(extends(&item.answer), 900);
    assert_eq!(host.reads.len(), read + 1, "{:?}", &host.reads[read..]);
}

/// The same where the subscription was LET GO OF, because no query was
/// open for a while. The requests are held from before; a query of the
/// ties has the events followed again, from the block the requests were
/// read at; and a query that asks for the requests then is not answered
/// from what was held over that time: it is read first.
#[test]
fn what_was_held_while_no_query_was_open_is_read_when_the_events_are_followed_again() {
    let mut host = Host::start();
    host.node.block = 100;
    host.node
        .requests
        .push(request_row(&[1u8; 32], 150, common::T + 3600));
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert_eq!(listed(&requests, &host.item(page).answer), [1]);
    // No query is open any more: at the subscription's next message it
    // is let go of.
    host.withdraw(page);
    host.block(101, vec![]);
    assert_eq!(host.let_go, [host.subscriptions[0]]);

    // The chain as it is when a query is opened again lists no request.
    host.node.requests.clear();
    let ties = Prepared::new(TIES);
    let keeps = host.open(ties.request("{}"));
    assert!(host.items(keeps).pop().expect("the ties").followed);
    assert_eq!(host.subscriptions.len(), 2);
    let read = host.reads.len();
    let page = host.open(requests.request("{}"));
    assert_eq!(listed(&requests, &host.item(page).answer), [0u8; 0]);
    assert_eq!(host.reads.len(), read + 1, "{:?}", &host.reads[read..]);
}

/// Fault looked for (by reading, at 4610a28dd6; not found): requests
/// carry no number, so an `Asked` that is sent again after the favor that
/// used its request would put the request back, as one that can be used.
/// WHEN IS AN EVENT SENT AGAIN. Within one subscription never: the node
/// sends each batch of a block's events once, the host passes each
/// message on once, and a block that is taken back ends the subscription
/// with `reset`. After a break: the next subscription is answered at
/// some block, and the node sends the blocks after that one, which are
/// blocks whose events were folded before where the answer is of an
/// earlier block than was heard. This is that case: a request is asked
/// for and used, the connection is lost, and the next subscription is
/// answered as of the block the requests were read at, BEFORE both.
/// What folded an event is read again when the events are followed
/// again, so the used request is listed at no moment after that.
#[test]
fn a_used_request_is_not_listed_again_when_the_node_sends_its_blocks_again() {
    let mut host = Host::start();
    host.node.block = 50;
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert_eq!(listed(&requests, &host.item(page).answer), [0u8; 0]);
    host.block(51, vec![said(asked([7u8; 32]))]);
    assert_eq!(listed(&requests, &host.item(page).answer), [7]);
    host.node.entry = 1;
    host.block(52, vec![said(recorded(1, "bob", 150, Some([7u8; 32])))]);
    assert_eq!(listed(&requests, &host.item(page).answer), [0u8; 0]);

    // Lost, and answered again as of block 50, where what is held is read
    // again. That read is held back, so that the blocks sent again
    // arrive before its answer.
    let read = host.reads.len();
    host.hold_reads = true;
    host.end_subscription("lost");
    host.node.block = 52;
    host.block(51, vec![said(asked([7u8; 32]))]);
    for item in host.items(page) {
        assert_eq!(listed(&requests, &item.answer), [0u8; 0], "listed again");
    }
    host.block(52, vec![said(recorded(1, "bob", 150, Some([7u8; 32])))]);
    host.hold_reads = false;
    host.answer_reads();
    let items = host.items(page);
    assert!(items.last().expect("an answer").followed);
    for item in items {
        assert_eq!(listed(&requests, &item.answer), [0u8; 0], "listed again");
    }
    // Read twice: the first answer is as of block 50, an earlier block
    // than the 52 that was heard, and is not taken (the picture does not
    // go back to before the favor); the next is as of block 52.
    assert_eq!(host.reads.len(), read + 2, "{:?}", &host.reads[read..]);
}

/// The same where NOBODY ASKS FOR THE REQUESTS while the node sends its
/// blocks again (another query keeps the events followed): the `Asked`
/// that is sent again is folded into what is held, which nobody is told.
/// A query that asks for the requests after that is not answered from it:
/// what folded an event before the break is read first.
#[test]
fn what_an_event_sent_again_put_back_is_read_over_before_anybody_is_told_it() {
    let mut host = Host::start();
    host.node.block = 50;
    let ties = Prepared::new(TIES);
    let keeps = host.open(ties.request("{}"));
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    host.block(51, vec![said(asked([7u8; 32]))]);
    host.node.entry = 1;
    host.block(52, vec![said(recorded(1, "bob", 150, Some([7u8; 32])))]);
    let item = host.items(page).pop().expect("an answer");
    assert_eq!(listed(&requests, &item.answer), [0u8; 0]);
    host.withdraw(page);

    // Lost, and answered again as of block 50; the node sends block 51.
    host.end_subscription("lost");
    host.node.block = 52;
    host.block(51, vec![said(asked([7u8; 32]))]);
    assert!(host.items(keeps).pop().expect("followed again").followed);
    // The requests are asked for: read, and the node lists none.
    let read = host.reads.len();
    let page = host.open(requests.request("{}"));
    assert_eq!(listed(&requests, &host.item(page).answer), [0u8; 0]);
    assert_eq!(host.reads.len(), read + 1, "{:?}", &host.reads[read..]);
}

/// The account signs OUT with a query open. Why the events are not
/// followed is said as that: nobody is signed in.
///
/// Fault caught (by reading, at 4610a28dd6): it said that another account
/// is signed in, and that its events would be followed.
#[test]
fn signing_out_says_that_nobody_is_signed_in_and_not_that_another_account_is() {
    let mut host = Host::start();
    let seen = Prepared::new(NOT_FOLLOWED);
    let page = host.open(seen.request("{}"));
    assert!(seen.read(&host.item(page).answer)["data"]["notFollowed"].is_null());
    host.hold_subscriptions = true;
    host.signs_in("");
    // (The plugin learns of it where it next asks the host who is signed
    // in: a query is opened.) Both say it.
    let asked = host.open(seen.request("{}"));
    for query in [asked, page] {
        let item = host.items(query).pop().expect("an answer as nobody");
        assert_eq!(
            seen.read(&item.answer)["data"]["notFollowed"],
            json!({"kind": "", "text": favor_client_plugin::picture::NOBODY})
        );
        assert!(!item.followed);
    }
}
