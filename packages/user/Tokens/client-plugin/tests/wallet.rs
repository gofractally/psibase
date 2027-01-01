//! The client plugin without a node and without a host: the broker's
//! messages are delivered by hand (`rt::testing`) and what the plugin sends
//! is read back.

mod played;

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{method, Connection, MethodNumber, Page};
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::api::{self, sync};
use tokens_core::events::{self, Audience, Event};
use tokens_core::ledger::Addr;

const VIEW: &str = "tokens/view";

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

/// What the node answers the wallet query: the first page of each of the
/// account's two lists, each row with its token, the watched tokens, and
/// which service bills. (THIS NETWORK NAMES `fuel`, not the base's
/// `vserver`: the wallet names no account of its own.)
const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[{"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[],"billingService":"fuel"}}"#;

/// What the plugin sent, without the runtime's own word to the host that
/// the plugin's state changed (`card_changed`: tested for itself).
fn sent() -> Vec<Envelope> {
    // (Nor the wait for a silence, which is the liveness's: its own tests.)
    played::sent_where_every_name_is_registered(plugin)
        .into_iter()
        .filter(|e| !(e.to == HOST && (e.method == "card_changed" || silence_wait(e))))
        .collect()
}

/// The liveness's one wait for a silence: a sleep of a stall's length,
/// by the host's clock. (Any other sleep would be a timer: none is.)
fn silence_wait(e: &Envelope) -> bool {
    e.method == "sleep"
        && psio::from_pssz::<args::sleep>(&e.body).is_ok_and(|s| (4_000..=5_200).contains(&s.ms))
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent
        .iter()
        .position(|e| e.method == method)
        .unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

fn events_of(sent: &[Envelope]) -> Vec<&str> {
    // (The liveness is told when its state changes: tested for itself.)
    sent.iter()
        .filter(|e| e.to == VIEWS && e.method != "liveness_changed")
        .map(|e| e.method.as_str())
        .collect()
}

/// Signs alice in and answers the plugin up to its subscription. Returns
/// the subscription's request.
fn start() -> u64 {
    broker::reset();
    played::reset();
    broker::login(plugin, "alice", "tokens", "c0ffee");
    // First the watch list, from the host's storage: empty.
    let range = one(sent(), "table_scan");
    assert_eq!(range.to, HOST);
    assert_eq!(
        psio::from_pssz::<args::table_scan>(&range.body)
            .unwrap()
            .table,
        "Watched"
    );
    broker::reply(
        plugin,
        range.request,
        OK,
        scanned(std::iter::empty(), &range.body),
    );
    // Then one subscription: the wallet query.
    let subscribe = one(sent(), "subscribe");
    let query = String::from_utf8(
        psio::from_pssz::<args::subscribe>(&subscribe.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap();
    assert!(
        query.contains("mine(user: \"alice\", first: 100)"),
        "{query}"
    );
    subscribe.request
}

fn answer(subscription: u64, block: u32) -> Vec<Envelope> {
    answer_with(subscription, block, SNAPSHOT)
}

/// The same, with a wallet of the test's own.
fn answer_with(subscription: u64, block: u32, snapshot: &str) -> Vec<Envelope> {
    let update = host::Update {
        block,
        answer: Some(snapshot.as_bytes().to_vec()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent()
}

fn block(subscription: u64, block: u32, events: Vec<Event>) -> Vec<Envelope> {
    let update = host::Update {
        block,
        answer: None,
        events: events.into_iter().map(body).collect(),
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent()
}

fn call<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    method: &str,
    args: Vec<u8>,
) -> Result<T, String> {
    broker::request(plugin, VIEW, 900, method, args);
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(900))
        .expect("a reply");
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<T>(&reply.body).unwrap())
}

fn balances() -> Connection<api::BalanceLine> {
    call("balances", psio::to_pssz(&(Page::first(10),))).unwrap()
}

#[test]
fn a_read_before_the_first_answer_waits_for_it() {
    let subscription = start();
    broker::request(plugin, VIEW, 7, "summary", psio::to_pssz(&()));
    assert!(
        sent().is_empty(),
        "nothing is answered before the wallet is read"
    );
    let out = answer(subscription, 40);
    assert_eq!(
        events_of(&out),
        ["token_changed", "balance_changed", "synced"]
    );
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(7))
        .expect("the summary");
    let summary: api::Summary = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        (
            summary.user.as_str(),
            summary.block,
            summary.status.as_str(),
            summary.balances
        ),
        ("alice", 40, sync::LIVE, 1)
    );
}

#[test]
fn events_change_the_tables_and_say_so() {
    let subscription = start();
    answer(subscription, 40);
    let page = balances();
    assert_eq!(page.block, 40);
    assert_eq!(page.edges.len(), 1);
    assert_eq!(
        (
            page.edges[0].node.amount.as_str(),
            page.edges[0].node.token.label.as_str()
        ),
        ("100.0000", "psi")
    );

    // A block with nothing for alice: the block moves on, nothing else.
    let out = block(subscription, 41, vec![]);
    assert_eq!(events_of(&out), ["synced"]);

    // bob pays alice 2.5.
    let (alice, bob) = (account("alice"), account("bob"));
    let paid = Event::Transferred {
        token: 1,
        seq: (1_800_000_000 << 32) | 1,
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr::own(alice),
        amount: 25000,
        to_terms: 0,
        flags: 0,
        memo: "hi".into(),
        data: vec![],
        by: bob,
    };
    let out = block(subscription, 42, vec![paid]);
    // In words for the client's frame, that the history moved, the line.
    assert_eq!(
        events_of(&out),
        ["notice", "history_changed", "balance_changed", "synced"]
    );
    let told = psio::from_pssz::<api::events::api::args::notice>(&one(out.clone(), "notice").body)
        .unwrap()
        .text;
    assert_eq!(told, "You received 2.5000 psi from bob: hi");
    let changed = one(out, "balance_changed");
    let line = psio::from_pssz::<api::events::api::args::balance_changed>(&changed.body)
        .unwrap()
        .balance;
    assert_eq!(line.amount, "102.5000");
    assert_eq!(balances().edges[0].node.amount, "102.5000");

    // alice sends carol 1, to be acknowledged: it waits in an escrow.
    let carol = account("carol");
    let waits = Event::Transferred {
        token: 1,
        seq: (1_800_000_000 << 32) | 2,
        from: Addr::own(alice),
        from_terms: 0,
        to: Addr {
            trustee: alice,
            beneficiary: carol,
            kind: tokens_core::kind::WAITING,
            tag: 7,
        },
        amount: 10000,
        to_terms: tokens_core::terms::WAITING,
        flags: 0,
        memo: "wait".into(),
        data: vec![],
        by: alice,
    };
    let out = block(subscription, 43, vec![waits]);
    assert_eq!(
        events_of(&out),
        [
            "history_changed",
            "balance_changed",
            "escrow_changed",
            "synced"
        ]
    );
    let waiting: Connection<api::PendingTransfer> =
        call("waiting", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(waiting.edges.len(), 1);
    let transfer = &waiting.edges[0].node;
    assert_eq!(
        (
            transfer.debitor.as_str(),
            transfer.amount.as_str(),
            transfer.incoming,
            transfer.token.as_str()
        ),
        ("carol", "1.0000", false, "psi")
    );
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (
            summary.block,
            summary.waiting_from_me,
            summary.waiting_for_me
        ),
        (43, 1, 0)
    );
}

#[test]
fn when_the_subscription_ends_the_plugin_says_stale_and_asks_again() {
    let subscription = start();
    answer(subscription, 40);
    broker::reply(
        plugin,
        subscription,
        ERROR,
        psio::to_pssz(&"the connection dropped".to_string()),
    );
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    // It reads its watch list and subscribes again, with no timer between.
    let range = one(out, "table_scan");
    // What it holds is still answered, and says it is not current.
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (
            summary.status.as_str(),
            summary.reason.as_str(),
            summary.block
        ),
        (sync::STALE, "the connection dropped", 40)
    );
    assert_eq!(balances().edges[0].node.amount, "100.0000");

    broker::reply(
        plugin,
        range.request,
        OK,
        scanned(std::iter::empty(), &range.body),
    );
    let again = one(sent(), "subscribe");
    let out = answer(again.request, 50);
    // No figure changed meanwhile. The wallet was read anew, so a page of
    // history a view shows is to be read again; and it is current again.
    assert_eq!(events_of(&out), ["history_changed", "synced"]);
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!((summary.status.as_str(), summary.block), (sync::LIVE, 50));
}

#[test]
fn a_command_is_a_request_one_transaction_and_its_outcome() {
    let subscription = start();
    answer(subscription, 40);
    let send = psio::to_pssz(&(
        1u32,
        "bob".to_string(),
        "5".to_string(),
        "lunch".to_string(),
        false,
    ));
    broker::request(plugin, VIEW, 11, "send", send);
    let out = sent();
    assert_eq!(events_of(&out), ["request_changed"]);
    let submit = one(out, "submit");
    assert_eq!(submit.to, HOST);
    assert_eq!(
        submit.on_behalf_of,
        Some(11),
        "the transaction is on behalf of the view's request"
    );
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, method!("transfer"));

    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xab; 32]),
            block: None,
            answers: None,
        }),
    );
    let out = sent();
    assert_eq!(events_of(&out), ["request_changed"]);
    let reply = out.iter().find(|e| e.in_reply_to == Some(11)).unwrap();
    assert_eq!(reply.method, OK);
    let receipt: api::Receipt = psio::from_pssz(&reply.body).unwrap();
    assert_eq!((receipt.request, receipt.transaction.len()), (1, 64));
    let requests: Connection<api::Request> =
        call("requests", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(requests.edges[0].node.status, api::status::CONFIRMED);
    assert_eq!(requests.edges[0].node.what, "send 5 psi to bob");

    // One that fails is a request that says so, and the caller's failure.
    let send = psio::to_pssz(&(
        1u32,
        "bob".to_string(),
        "5".to_string(),
        String::new(),
        false,
    ));
    broker::request(plugin, VIEW, 12, "send", send);
    let submit = one(sent(), "submit");
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"insufficient balance".to_string()),
    );
    let out = sent();
    let reply = out.iter().find(|e| e.in_reply_to == Some(12)).unwrap();
    assert_eq!(reply.method, ERROR);
    let requests: Connection<api::Request> =
        call("requests", psio::to_pssz(&(Page::first(1),))).unwrap();
    assert_eq!(
        (
            requests.edges[0].node.status.as_str(),
            requests.edges[0].node.error.as_str()
        ),
        (api::status::FAILED, "insufficient balance")
    );
    assert!(requests.page_info.has_next_page);

    // Bad input never reaches the host.
    let send = psio::to_pssz(&(
        1u32,
        "bob".to_string(),
        "five".to_string(),
        String::new(),
        false,
    ));
    broker::request(plugin, VIEW, 13, "send", send);
    let out = sent();
    assert!(out.iter().all(|e| e.method != "submit"));
    assert_eq!(
        out.iter()
            .find(|e| e.in_reply_to == Some(13))
            .unwrap()
            .method,
        ERROR
    );
}

#[test]
fn another_apps_plugin_may_not_give_the_wallets_commands() {
    let subscription = start();
    answer(subscription, 40);
    let send = psio::to_pssz(&(
        1u32,
        "mallory".to_string(),
        "5".to_string(),
        String::new(),
        false,
    ));
    broker::request(plugin, "shop", 21, "send", send);
    let out = sent();
    assert!(out.iter().all(|e| e.method != "submit"));
    let reply = out.iter().find(|e| e.in_reply_to == Some(21)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body)
        .unwrap()
        .contains("shop may not"));
}

/// The wallet's first answer with one of its lists said to have more.
fn started_with_more(list_with_more: &str) -> u64 {
    let subscription = start();
    let needle = format!(r#""{list_with_more}":{{"edges":["#);
    let at = SNAPSHOT.find(&needle).expect("the list");
    let end = at
        + SNAPSHOT[at..]
            .find(r#""pageInfo":{"hasNextPage":false}"#)
            .expect("its page info");
    let mut first_page = SNAPSHOT.to_string();
    first_page.replace_range(
        end..end + r#""pageInfo":{"hasNextPage":false}"#.len(),
        r#""pageInfo":{"hasNextPage":true}"#,
    );
    let update = host::Update {
        block: 40,
        answer: Some(first_page.into_bytes()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent();
    subscription
}

/// An answer as the client gives it to `host.read`: the bytes, and the
/// block the node's reply was stamped with (here: the number the answer
/// itself names as `headBlock`, so that the tests say one number).
fn stamped(body: Vec<u8>) -> psibase_client_plugin::stamp::Stamped {
    let text = String::from_utf8(body.clone()).unwrap();
    let number = text.split("\"headBlock\":").nth(1).and_then(|rest| {
        rest.trim_matches(|c: char| !c.is_ascii_digit())
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|n| n.parse().ok())
    });
    psibase_client_plugin::stamp::Stamped {
        body,
        block: number.map(|number| psibase_client_plugin::stamp::Stamp {
            number,
            id: "ab".repeat(32),
        }),
    }
}

fn query_of(envelope: &Envelope) -> String {
    String::from_utf8(
        psio::from_pssz::<args::query>(&envelope.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap()
}

const CAT: &str = r#""token":{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"1000","retired":"0","maxIssued":"100000","icon":null,"name":"cat"}"#;

#[test]
fn a_list_goes_on_at_the_node_after_what_the_view_holds() {
    // The service says alice holds more than the page it answered.
    started_with_more("mine");
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert!(
        summary.more_balances && summary.balances == 1,
        "the count is of the first page, and says there are more"
    );
    // The table's page ends where the table does, and says where to go on.
    let page = balances();
    assert_eq!(page.edges.len(), 1);
    assert!(page.page_info.has_next_page);
    assert_eq!(page.page_info.end_cursor, "n:0:");

    // Going on: ONE query, for the rows after the last key the view holds
    // (her balance of token 1): where that is needs no asking.
    let next = Page::after(10, page.page_info.end_cursor.clone());
    broker::request(plugin, VIEW, 901, "balances", psio::to_pssz(&(next,)));
    let asked = one(sent(), "read");
    let text = query_of(&asked);
    assert!(
        text.contains(r#"mine(user: "alice", first: 10, after: "1/alice/0/0")"#)
            && text.contains("headBlock"),
        "{text}"
    );
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{{"node":{{"tokenId":7,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"250","terms":3,"orders":0,{CAT}}}}}],
        "pageInfo":{{"hasNextPage":false}}}},"headBlock":77}}}}"#
    );
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&stamped(rows.into_bytes())),
    );
    let out = sent();
    assert!(out
        .iter()
        .all(|e| e.method != "query" && e.method != "read"));
    let reply = out
        .into_iter()
        .find(|e| e.in_reply_to == Some(901))
        .expect("the page");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    let page: Connection<api::BalanceLine> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(page.edges.len(), 1);
    assert_eq!(
        (
            page.edges[0].node.amount.as_str(),
            page.edges[0].node.token.label.as_str()
        ),
        ("2.50", "alice.cat")
    );
    assert!(!page.page_info.has_next_page);
    assert_eq!(page.block, 77, "stamped with the block it was read at");
    // What was read there is not kept: the tables hold the first page.
    assert_eq!(balances().edges.len(), 1);
    // Such a list is read forward only, and a cursor that is not the service's is not put in a query.
    let back: Result<Connection<api::BalanceLine>, String> =
        call("balances", psio::to_pssz(&(Page::before(10, "n:0:1"),)));
    assert!(back.unwrap_err().contains("forward"));
    let bad: Result<Connection<api::BalanceLine>, String> = call(
        "balances",
        psio::to_pssz(&(Page::after(10, "n:0:1\") { x }"),)),
    );
    assert!(bad.is_err());
    assert!(sent()
        .iter()
        .all(|e| e.method != "query" && e.method != "read"));
}

#[test]
fn a_node_page_with_no_row_of_the_kind_is_answered_empty_and_not_followed_in_the_same_call() {
    // What is held for alice past the tables is among the rows she is the
    // beneficiary of, with her balances and what waits for her: one list.
    // A page of it that has no escrow (here: a balance) is answered as it
    // is: empty, with more to follow. One call never reads on by itself.
    started_with_more("mine");
    let table: Connection<api::Held> =
        call("held_for_me", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert!(table.edges.is_empty() && table.page_info.has_next_page);
    assert_eq!(table.page_info.end_cursor, "n:0:");
    broker::request(
        plugin,
        VIEW,
        911,
        "held_for_me",
        psio::to_pssz(&(Page::after(10, "n:0:"),)),
    );
    let asked = one(sent(), "read");
    assert!(
        query_of(&asked).contains(r#"mine(user: "alice", first: 10, after: "1/alice/0/0")"#),
        "{}",
        query_of(&asked)
    );
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{{"node":{{"tokenId":7,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"250","terms":3,"orders":0,{CAT}}}}}],
        "pageInfo":{{"hasNextPage":true}}}},"headBlock":78}}}}"#
    );
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&stamped(rows.into_bytes())),
    );
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read"),
        "the call does not read on by itself"
    );
    let reply = out
        .into_iter()
        .find(|e| e.in_reply_to == Some(911))
        .expect("the page");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    let page: Connection<api::Held> = psio::from_pssz(&reply.body).unwrap();
    assert!(page.edges.is_empty() && page.page_info.has_next_page);
    assert_eq!(page.page_info.end_cursor, "n:0:7/alice/0/0");
}

/// The fault this replaces: a list was continued after where the node's
/// first page ends NOW. With rows inside the held stretch gone since, that
/// page reaches further than the view ever held, and the rows between
/// were in neither (logic's own test of the same name says it with a
/// ledger: five wait, the view holds two, one of the two is taken).
#[test]
fn a_list_goes_on_after_what_the_view_holds_with_no_row_lost_and_none_twice() {
    let subscription = start();
    let waits = |tag: &str, amount: &str| {
        format!(
            r#"{{"node":{{"tokenId":1,"trustee":"bob","beneficiary":"alice","kind":WAITING,"tag":"{tag}","amount":"{amount}","terms":67,"orders":0,
            "token":{{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}}}}"#
        )
        .replace("WAITING", &tokens_core::kind::WAITING.to_string())
    };
    let (first, second, third) = (
        "1",
        "2",
        // A tag is its decimal digits in a row, a cursor and a query, exactly:
        // this one is above 2^53.
        "9007199254740993",
    );
    // The rows alice is the beneficiary of: her balance, then two of the
    // transfers that wait for her, and more after them.
    let own_row_end = "}}}],\n    \"pageInfo\":{\"hasNextPage\":false}}";
    assert!(SNAPSHOT.contains(own_row_end));
    let first_page = SNAPSHOT.replacen(
        own_row_end,
        &format!(
            r#"}}}}}},{},{}],"pageInfo":{{"hasNextPage":true}}}}"#,
            waits(first, "10"),
            waits(second, "20")
        ),
        1,
    );
    let update = host::Update {
        block: 40,
        answer: Some(first_page.into_bytes()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    // What their sender said is in no row of an address: ONE query for
    // both, the transfers by their numbers (a waiting transfer's tag is
    // the number of the transfer that sent it), before the tables are
    // written. No query of one aliased read for each.
    let asked = one(sent(), "query");
    let text = query_of(&asked);
    assert_eq!(
        text,
        format!(
            r#"query {{ transfers(user: "alice", seqs: ["{first}", "{second}"]) {{ seq tokenId to memo }} }}"#
        )
    );
    assert!(!text.contains("m0:"), "{text}");
    // (The second's entry is gone from the log: null in its place.)
    let memos = format!(
        r#"{{"data":{{"transfers":[{{"seq":"{first}","tokenId":1,"to":{{"trustee":"bob","beneficiary":"alice","kind":1,"tag":"{first}"}},"memo":"rent"}},null]}}}}"#
    );
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&memos.into_bytes()),
    );
    sent();
    let table: Connection<api::PendingTransfer> =
        call("waiting", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(table.edges.len(), 2);
    // The one whose entry the log had says its memo; the other is shown
    // without one.
    assert_eq!(
        table
            .edges
            .iter()
            .map(|e| e.node.memo.as_str())
            .collect::<Vec<_>>(),
        ["rent", ""]
    );
    assert_eq!(table.page_info.end_cursor, "n:0:");
    // Whatever became of the rows the view holds, it goes on after the
    // last key it EVER held of the list (the second), with that key as the
    // cursor and nothing asked to learn it.
    broker::request(
        plugin,
        VIEW,
        920,
        "waiting",
        psio::to_pssz(&(Page::after(10, "n:0:"),)),
    );
    let asked = one(sent(), "read");
    let text = query_of(&asked);
    assert!(
        text.contains(&format!(
            r#"mine(user: "alice", first: 10, after: "1/bob/1/{second}")"#
        )),
        "{text}"
    );
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":9}}}}"#,
        waits(third, "30")
    );
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&stamped(rows.into_bytes())),
    );
    // (The memo of the page's one transfer: the same one query.)
    let asked = one(sent(), "query");
    // (Its number, every digit of it: it is above 2^53.)
    assert!(
        query_of(&asked).contains(&format!(r#"seqs: ["{third}"]"#)),
        "{}",
        query_of(&asked)
    );
    let memos = format!(
        r#"{{"data":{{"transfers":[{{"seq":"{third}","tokenId":1,"to":{{"trustee":"bob","beneficiary":"alice","kind":1,"tag":"{third}"}},"memo":"third"}}]}}}}"#
    );
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&memos.into_bytes()),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(920))
        .expect("the page");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    let page: Connection<api::PendingTransfer> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        page.edges
            .iter()
            .map(|e| (e.node.tag, e.node.memo.as_str()))
            .collect::<Vec<_>>(),
        [(9_007_199_254_740_993u64, "third")]
    );
    assert_eq!(page.block, 9);
    assert!(
        !page.page_info.has_next_page,
        "the transfers alice sent are held whole: nothing goes on"
    );
}

#[test]
fn a_query_the_node_refuses_is_said_and_fails_the_reads_that_waited() {
    let subscription = start();
    // Reads that arrive before the first answer wait for it.
    broker::request(plugin, VIEW, 7, "summary", psio::to_pssz(&()));
    broker::request(
        plugin,
        VIEW,
        8,
        "balances",
        psio::to_pssz(&(Page::first(10),)),
    );
    assert!(sent().is_empty());
    // The node refuses the query (the host's word for it, with the node's).
    broker::reply(
        plugin,
        subscription,
        ERROR,
        psio::to_pssz(&"refused: the node refused the query (400): no field wallet".to_string()),
    );
    let out = sent();
    // The state says so...
    let summary: api::Summary = psio::from_pssz(
        &out.iter()
            .find(|e| e.in_reply_to == Some(7))
            .expect("the summary")
            .body,
    )
    .unwrap();
    assert_eq!(
        (summary.status.as_str(), summary.reason.as_str()),
        (
            sync::FAILED,
            "the node refused the query (400): no field wallet"
        )
    );
    assert_eq!(events_of(&out), ["stale"]);
    // ...the read that waited fails, with a kind a view shows...
    let read = out
        .iter()
        .find(|e| e.in_reply_to == Some(8))
        .expect("the read's answer");
    assert_eq!(read.method, ERROR);
    assert!(psio::from_pssz::<String>(&read.body)
        .unwrap()
        .starts_with("refused: the node refused the query (400)"));
    // ...and so does one made now; the summary still answers.
    let later: Result<Connection<api::BalanceLine>, String> =
        call("balances", psio::to_pssz(&(Page::first(10),)));
    assert!(later.unwrap_err().starts_with("refused: "));
    // The plugin asked again at once and keeps no timer: when the next
    // subscription is sent to the node is the host's schedule.
    assert!(out.iter().all(|e| e.method != "sleep"));
    let again = resubscribed(out);
    // An answer that says the query is not the service's (GraphQL errors
    // with status 200): the same, and the stream is let go of.
    let errors = br#"{"errors":[{"message":"Unknown field \"mine\" on type \"Query\""}]}"#.to_vec();
    let update = host::Update {
        block: 41,
        answer: Some(errors),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, again.request, NEXT, psio::to_pssz(&update));
    let out = sent();
    let cancel = one(out.clone(), "cancel");
    assert_eq!(
        (
            cancel.to.as_str(),
            psio::from_pssz::<u64>(&cancel.body).unwrap()
        ),
        (HOST, again.request)
    );
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(summary.status, sync::FAILED);
    assert!(
        summary.reason.contains("Unknown field"),
        "{}",
        summary.reason
    );
    // Asked again; answered: live, and reads answer.
    let third = resubscribed(out);
    let out = answer(third.request, 50);
    assert!(events_of(&out).contains(&"synced"));
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!((summary.status.as_str(), summary.block), (sync::LIVE, 50));
    assert_eq!(balances().edges.len(), 1);
}

/// The plugin asks again: its watch list from the host's storage (empty),
/// then the subscription.
fn resubscribed(out: Vec<Envelope>) -> Envelope {
    let range = one(out, "table_scan");
    broker::reply(
        plugin,
        range.request,
        OK,
        scanned(std::iter::empty(), &range.body),
    );
    one(sent(), "subscribe")
}

#[test]
fn after_a_reset_every_row_is_stale_until_read_again_and_the_new_answer_stands_whatever_its_block()
{
    // The socket says the chain went another way (EventsReset: the host
    // ends the subscription with the kind `reset`). A lower block on
    // another branch cannot be told from an older answer by its number,
    // so THIS is where a fork is learned of: what is held is stale, the
    // wallet is read again, and the new answer replaces every row, also
    // when it is of an earlier block than what was held.
    let subscription = start();
    answer(subscription, 40);
    assert_eq!(balances().edges[0].node.amount, "100.0000");
    broker::reply(
        plugin,
        subscription,
        ERROR,
        psio::to_pssz(&"reset: the chain switched forks".to_string()),
    );
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (summary.status.as_str(), summary.block),
        (sync::STALE, 40),
        "what is held is said to be stale, as of where it was"
    );
    // Asked again at once (the host decides when the node is asked).
    let again = resubscribed(out);
    let other_branch = SNAPSHOT.replace(r#""amount":"1000000""#, r#""amount":"250000""#);
    let update = host::Update {
        block: 38,
        answer: Some(other_branch.into_bytes()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, again.request, NEXT, psio::to_pssz(&update));
    let out = sent();
    assert!(
        events_of(&out).contains(&"balance_changed") && events_of(&out).contains(&"synced"),
        "{:?}",
        events_of(&out)
    );
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (summary.status.as_str(), summary.block),
        (sync::LIVE, 38),
        "the other branch's answer stands, though its block is lower"
    );
    assert_eq!(balances().edges[0].node.amount, "25.0000");
}

#[test]
fn the_runtime_says_that_the_state_changed_and_not_with_every_block() {
    let subscription = start();
    // The first answer fills the tables: said once.
    let update = host::Update {
        block: 40,
        answer: Some(SNAPSHOT.as_bytes().to_vec()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    let said = |sent: Vec<Envelope>| {
        sent.iter()
            .filter(|e| e.to == HOST && e.method == "card_changed")
            .count()
    };
    assert_eq!(
        said(played::sent_where_every_name_is_registered(plugin)),
        1,
        "the tables were written: whoever shows a summary is told"
    );
    // Blocks with nothing for alice: the block the tables are as of moves
    // (bookkeeping), and nobody is told anything changed.
    for block in 41..46 {
        broker::advance(1_000);
        let update = host::Update {
            block,
            answer: None,
            events: vec![],
            time: None,
        };
        broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
        assert_eq!(
            said(played::sent_where_every_name_is_registered(plugin)),
            0,
            "block {block}: nothing of alice's changed"
        );
    }
    // A transfer to alice: said, once.
    let (alice, bob) = (account("alice"), account("bob"));
    let paid = Event::Transferred {
        token: 1,
        seq: (1_800_000_000 << 32) | 1,
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr::own(alice),
        amount: 25000,
        to_terms: 0,
        flags: 0,
        memo: "hi".into(),
        data: vec![],
        by: bob,
    };
    broker::advance(1_000);
    let update = host::Update {
        block: 46,
        answer: None,
        events: vec![body(paid)],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    assert_eq!(said(played::sent_where_every_name_is_registered(plugin)), 1);
}

#[test]
fn the_list_of_issued_tokens_is_read_once_and_follows_the_users_own_creations_and_nothing_is_read_again_on_a_timer(
) {
    let subscription = start();
    answer(subscription, 40);
    let token = |id: u32, name: &str, flags: u8| {
        format!(
            r#"{{"id":{id},"precision":2,"flags":{flags},"issuer":"alice","issued":"0","retired":"0","maxIssued":"100000","icon":null,"name":"{name}"}}"#
        )
    };
    let issued = |sent: Vec<Envelope>, request: u64| -> Connection<api::TokenInfo> {
        let reply = sent
            .into_iter()
            .find(|e| e.in_reply_to == Some(request))
            .expect("the list");
        assert_eq!(
            reply.method,
            OK,
            "{:?}",
            psio::from_pssz::<String>(&reply.body)
        );
        psio::from_pssz(&reply.body).unwrap()
    };
    // The first look reads the list from the node: alice issues token 7.
    broker::request(
        plugin,
        VIEW,
        930,
        "issued_tokens",
        psio::to_pssz(&(Page::first(10),)),
    );
    // (For the block the tables are at, 40: a list of before it could
    // lack a token the user created just before.)
    let asked = one(sent(), "read_at");
    let read = psio::from_pssz::<args::read_at>(&asked.body).unwrap();
    assert_eq!(read.at_least, 40);
    let text = String::from_utf8(read.request.body).unwrap();
    assert!(text.contains("issuedTokens("), "{text}");
    assert!(
        !text.contains("ownedTokens") && !text.contains("ownershipPending"),
        "{text}"
    );
    let list = psibase_client_plugin::stamp::Stamped {
        body: format!(
            r#"{{"data":{{"issuedTokens":{{"edges":[{{"node":{}}}],"pageInfo":{{"hasNextPage":false}}}}}}}}"#,
            token(7, "cat", 0)
        )
        .into_bytes(),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: 40,
            id: "ab".repeat(32),
        }),
    };
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&list));
    let first = issued(sent(), 930);
    assert_eq!(first.edges.len(), 1);
    assert_eq!(
        (
            first.edges[0].node.issuer.as_str(),
            first.edges[0].node.issuer_sees_all
        ),
        ("alice", false)
    );

    // Alice creates token 9, letting its issuer see all: the service says
    // who created it, and the table follows (the token is new to the list:
    // its details are asked for once).
    let alice = account("alice");
    let created = |token: u32, issuer: u64, flags: u8| Event::TokenCreated {
        token,
        precision: 2,
        max_issued: 100_000,
        issuer,
        flags,
    };
    let out = block(subscription, 41, vec![created(9, alice, 16)]);
    assert!(out.iter().all(|e| e.method != "sleep"), "no timer");
    // The read is made because of an event of block 41: it asks for that
    // block or later (the client asks again while the node answers below it).
    let asked = one(out, "read_at");
    let read = psio::from_pssz::<args::read_at>(&asked.body).unwrap();
    assert_eq!(read.at_least, 41);
    assert!(String::from_utf8(read.request.body)
        .unwrap()
        .contains("token(tokenId: 9)"));
    let answer = psibase_client_plugin::stamp::Stamped {
        body: format!(r#"{{"data":{{"token":{}}}}}"#, token(9, "dog", 16)).into_bytes(),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: 41,
            id: "ab".repeat(32),
        }),
    };
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&answer));
    let out = sent();
    assert!(events_of(&out).contains(&"issued_changed"));
    let list: Connection<api::TokenInfo> =
        call("issued_tokens", psio::to_pssz(&(Page::first(10),))).unwrap();
    let rows: Vec<(u32, &str, bool)> = list
        .edges
        .iter()
        .map(|e| (e.node.id, e.node.issuer.as_str(), e.node.issuer_sees_all))
        .collect();
    assert_eq!(rows, [(7, "alice", false), (9, "alice", true)]);
    // The same creation told again changes nothing and asks the node nothing.
    let out = block(subscription, 42, vec![created(9, alice, 16)]);
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read_at" && e.method != "sleep"),
        "{out:?}"
    );
    assert!(!events_of(&out).contains(&"issued_changed"));
    // A token somebody else created is not in alice's list: a token's
    // issuer is the account that created it, and nothing else puts one there.
    let out = block(subscription, 43, vec![created(11, account("bob"), 0)]);
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read_at"),
        "{out:?}"
    );
    assert!(!events_of(&out).contains(&"issued_changed"));
    let list: Connection<api::TokenInfo> =
        call("issued_tokens", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(
        list.edges.iter().map(|e| e.node.id).collect::<Vec<_>>(),
        [7, 9]
    );
}

#[test]
fn the_first_payment_of_a_token_is_claimed_with_the_tokens_acceptance_in_one_transaction() {
    let subscription = start();
    answer(subscription, 40);
    let (alice, bob) = (account("alice"), account("bob"));
    // Bob sends alice two payments of token 7, which she has not accepted:
    // they wait, held under bob.
    let waits = |tag: u64, amount: u64| Event::Transferred {
        token: 7,
        seq: tag,
        from: tokens_core::ledger::Addr::own(bob),
        from_terms: 0,
        to: tokens_core::ledger::Addr::tagged(bob, alice, tokens_core::kind::WAITING, tag),
        to_terms: tokens_core::terms::WAITING,
        amount,
        flags: 0,
        memo: "for you".into(),
        data: vec![],
        by: bob,
    };
    let out = block(subscription, 41, vec![waits(0xa1, 250), waits(0xa2, 100)]);
    // (The token is new to the wallet: its details are asked for.)
    for asked in out.iter().filter(|e| e.method == "query") {
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(
                &format!(
                    r#"{{"data":{{"tokens":[{{{}}}]}}}}"#,
                    CAT.trim_start_matches(r#""token":"#)
                        .trim_start_matches('{')
                        .trim_end_matches('}')
                )
                .into_bytes(),
            ),
        );
    }
    sent();
    let standing = |accepted: bool| {
        let own = if accepted {
            r#"{"amount":"0"}"#
        } else {
            "null"
        };
        format!(r#"{{"data":{{"address":{own},"holder":"none",{CAT}}}}}"#).into_bytes()
    };
    let claim = |request: u64, tag: u64, accepted: bool| -> Vec<MethodNumber> {
        let args = psio::to_pssz(&(7u32, "bob".to_string(), tag, "thanks".to_string()));
        broker::request(plugin, VIEW, request, "accept", args);
        // Whether she has accepted the token is asked of the node, by key.
        let asked = one(sent(), "query");
        let query = query_of(&asked);
        assert!(
            query.contains(
                r#"address(tokenId: 7, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#
            ),
            "{query}"
        );
        assert!(
            query.contains(r#"holder(tokenId: 7, account: "alice")"#),
            "{query}"
        );
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(&standing(accepted)),
        );
        let submit = one(sent(), "submit");
        let actions = psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions;
        broker::reply(
            plugin,
            submit.request,
            OK,
            psio::to_pssz(&host::Applied {
                id: Some([0xab; 32]),
                block: None,
                answers: None,
            }),
        );
        let out = sent();
        assert_eq!(
            out.iter()
                .find(|e| e.in_reply_to == Some(request))
                .unwrap()
                .method,
            OK
        );
        actions.into_iter().map(|a| a.method).collect()
    };
    // The first: ONE transaction, the acceptance of the token and then the
    // claim. Neither is applied without the other.
    assert_eq!(
        claim(51, 0xa1, false),
        [method!("accept"), method!("transfer")]
    );
    // Once she has accepted the token a claim is the claim alone.
    assert_eq!(claim(52, 0xa2, true), [method!("transfer")]);

    // Accepting the token by itself is one action of its own.
    broker::request(plugin, VIEW, 53, "accept_token", psio::to_pssz(&(7u32,)));
    let submit = one(sent(), "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!(
        actions.iter().map(|a| a.method).collect::<Vec<_>>(),
        [method!("accept")]
    );
}

/// The service's transfer of token 1, packed as the service's own wrapper packs it.
fn transfer(from: tokens::Address, to: tokens::Address, units: u64, memo: &str) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let memo = psibase::Memo::try_from(memo.to_string()).unwrap();
    let action = tokens::Wrapper::pack().transfer(
        1,
        from,
        to,
        psibase::services::token_types::Quantity::new(units),
        memo,
        vec![],
        tokens::TransferFlags::NONE,
        tokens::Terms::NONE,
    );
    action.rawData.to_vec()
}

fn own() -> tokens::Address {
    tokens::Address::own(psibase::AccountNumber::new(account("alice")))
}

type Store = std::collections::BTreeMap<(String, Vec<u8>), Vec<u8>>;

/// What a host answers `table_scan`: the page asked for, of the rows it
/// keeps under that table, read as every table's page is read
/// (`psibase_client_plugin::store::Store::scan`).
fn scanned<'a>(
    rows: impl Iterator<Item = (&'a (String, Vec<u8>), &'a Vec<u8>)>,
    body: &[u8],
) -> Vec<u8> {
    let asked = psio::from_pssz::<args::table_scan>(body).unwrap();
    let mut store = psibase_client_plugin::store::Store::default();
    for ((table, key), value) in rows {
        store
            .tables
            .entry(table.clone())
            .or_default()
            .insert(key.clone(), value.clone());
    }
    psio::to_pssz(&store.scan(&asked.table, &asked.page).unwrap())
}

/// Answers what the plugin asks of the host's storage and of its
/// presenting, until it asks no more. Returns everything else it sent.
fn host_serves(store: &mut Store) -> Vec<Envelope> {
    let mut rest = Vec::new();
    loop {
        let out = sent();
        if out.is_empty() {
            return rest;
        }
        for e in out {
            if e.to != HOST || e.in_reply_to.is_some() || e.request == 0 {
                rest.push(e);
                continue;
            }
            match e.method.as_str() {
                "table_get" => {
                    let get = psio::from_pssz::<args::table_get>(&e.body).unwrap();
                    broker::reply(
                        plugin,
                        e.request,
                        OK,
                        psio::to_pssz(&store.get(&(get.table, get.key)).cloned()),
                    );
                }
                "table_scan" => {
                    broker::reply(plugin, e.request, OK, scanned(store.iter(), &e.body));
                }
                "table_apply" => {
                    for write in psio::from_pssz::<args::table_apply>(&e.body)
                        .unwrap()
                        .writes
                    {
                        match write.value {
                            Some(value) => store.insert((write.table, write.key), value),
                            None => store.remove(&(write.table, write.key)),
                        };
                    }
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&true));
                }
                "present" | "dismiss" | "dismiss_to" => {
                    broker::reply(plugin, e.request, OK, Vec::new());
                    rest.push(e);
                }
                // The plugin that asks has its transaction 81 open, or none.
                "tx_callers" => broker::reply(
                    plugin,
                    e.request,
                    OK,
                    psio::to_pssz(&(!NO_TRANSACTION.get()).then_some(81u64)),
                ),
                _ => rest.push(e),
            }
        }
    }
}

/// One call with the host serving storage: the reply's method and body,
/// and what else was sent.
fn asks(
    store: &mut Store,
    from: &str,
    method: &str,
    body: Vec<u8>,
) -> (Result<Vec<u8>, String>, Vec<Envelope>) {
    broker::request(plugin, from, 700, method, body);
    let out = host_serves(store);
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(700))
        .unwrap_or_else(|| panic!("no reply to {method}: {out:?}"))
        .clone();
    let result = if reply.method == OK {
        Ok(reply.body)
    } else {
        Err(psio::from_pssz::<String>(&reply.body).unwrap())
    };
    (result, out)
}

/// The shop asks alice for a standing permission (2 a payment, 5 in any
/// 30 days, of token 1) and is told she has to decide: the request's id.
fn shop_asks(store: &mut Store) -> String {
    let (reply, out) = asks(
        store,
        "shop",
        "request_permission",
        psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32)),
    );
    let said = reply.unwrap_err();
    assert!(said.starts_with("needs-user: tokens "), "{said}");
    assert!(
        !said.contains("shop-"),
        "an id says nothing of who asked: {said}"
    );
    assert!(
        events_of(&out).contains(&"decisions_changed"),
        "a request that appears is said"
    );
    said.split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string()
}

/// The request as the list of what was asked has it (for the account the
/// wallet is entered as), whatever its state.
fn the_request(store: &mut Store, id: &str) -> Option<api::Asking> {
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(100),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    list.edges
        .into_iter()
        .map(|e| e.node)
        .find(|asking| asking.id == id)
}

const NO_REQUEST: &str = "no-request: there is no such request to decide here";

fn by_id(store: &mut Store, id: &str) -> Result<api::Requested, String> {
    asks(store, VIEW, "request", psio::to_pssz(&(id.to_string(),)))
        .0
        .map(|body| psio::from_pssz(&body).unwrap())
}

fn permissions(store: &mut Store) -> Vec<api::StandingPermission> {
    let list: Connection<api::StandingPermission> = psio::from_pssz(
        &asks(
            store,
            VIEW,
            "permissions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    list.edges.into_iter().map(|e| e.node).collect()
}

fn wallet_of_alice() -> Store {
    let subscription = start();
    answer(subscription, 40);
    Store::new()
}

// ---------------------------------------------------------------------
// The read grant: an app reads the user's balances and accepted tokens
// only once the user has let it, and only that user's, and only that app.

const NOT_GRANTED: &str = "not-granted: ";

/// The reads, as `app`'s plugin makes them, where none is granted:
/// each fails the same way, and nothing is asked of the node or the user.
fn reads_are_not_granted(store: &mut Store, app: &str) {
    for (method, body) in [
        ("balances_of_user", psio::to_pssz(&(Page::first(10),))),
        ("balance_of_user", psio::to_pssz(&(1u32,))),
        ("sources_of_user", psio::to_pssz(&(1u32,))),
        ("acceptances", psio::to_pssz(&(Page::first(10),))),
        ("acceptance", psio::to_pssz(&(1u32,))),
    ] {
        let (reply, out) = asks(store, app, method, body);
        let said = reply.unwrap_err();
        assert!(
            said.starts_with(NOT_GRANTED) && said.contains(app),
            "{method} for {app}: {said}"
        );
        assert!(
            !out.iter()
                .any(|e| e.method == "query" || e.method == "present"),
            "{method}: nothing is read and nobody is asked"
        );
    }
}

/// WHERE A TOKEN CAN BE PAID FROM, as an app the user lets read is told:
/// her own balance first, then her sub-accounts of that token, then what
/// others hold for her that SHE may take out. Not what only the holder
/// may take out, not what is frozen or empty, not another token's.
#[test]
fn an_app_with_the_read_grant_is_told_where_a_token_can_be_paid_from() {
    let token = r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;
    let other = r#""token":{"id":2,"precision":2,"flags":0,"issuer":"bob","issued":"10000","retired":"0","maxIssued":"1000000","icon":null,"name":"tea"}"#;
    let rent = api::tag_of_name("rent").unwrap();
    let row = |id: u32, trustee: &str, kind: u8, tag: u64, amount: &str, terms: u8, token: &str| {
        format!(
            r#"{{"node":{{"tokenId":{id},"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"{tag}","amount":"{amount}","terms":{terms},"orders":0,{token}}}}}"#
        )
    };
    let rows = [
        row(1, "alice", 0, 0, "1000000", 3, token),
        // Held by the asking app for her, hers to take out; listed after her sub-account.
        row(1, "shop", 16, 0, "25000", 2, token),
        // Held by ANOTHER app for her: not this app's to ask about, so not offered to it.
        row(1, "bridge", 16, 0, "33000", 2, token),
        // Held for her by an account outside any app's escrow (a type under 16): hers to pay from.
        row(1, "carol", 3, 0, "10000", 2, token),
        row(
            1,
            "alice",
            api::sub_account::KEPT,
            rent,
            "400000",
            api::sub_account::KEPT_TERMS,
            token,
        ),
        // Only the holder may take it out; empty; of another token: none is listed.
        row(1, "shop", 20, 0, "70000", 1, token),
        row(1, "bazaar", 16, 0, "0", 0x02 | 0x20, token),
        row(2, "bridge", 16, 0, "500", 2, other),
    ];
    let at = SNAPSHOT.find(r#""mine":{"edges":["#).unwrap() + r#""mine":{"edges":["#.len();
    let end = at
        + SNAPSHOT[at..]
            .find(
                r#"],
    "pageInfo""#,
            )
            .expect("the end of the list");
    let mut snapshot = SNAPSHOT.to_string();
    snapshot.replace_range(at..end, &rows.join(","));
    let subscription = start();
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 40,
            answer: Some(snapshot.into_bytes()),
            events: vec![],
            time: None,
        }),
    );
    sent();
    let mut store = Store::new();
    // Without the grant: refused as every read is (`reads_are_not_granted` lists it).
    assert!(asks(
        &mut store,
        "shop",
        "sources_of_user",
        psio::to_pssz(&(1u32,))
    )
    .0
    .unwrap_err()
    .starts_with(NOT_GRANTED));
    let id = asks_to_read(&mut store, "shop").unwrap_err();
    asks(&mut store, VIEW, "decide", psio::to_pssz(&(id, true)))
        .0
        .unwrap();
    let sources: Vec<api::Source> = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "sources_of_user",
            psio::to_pssz(&(1u32,)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    let told: Vec<_> = sources
        .iter()
        .map(|s| {
            (
                s.what.as_str(),
                s.from.trustee.as_str(),
                s.from.beneficiary.as_str(),
                s.from.kind,
                s.name.as_str(),
                s.amount.as_str(),
                s.units,
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("balance", "", "", 0, "", "100.0000", 1_000_000),
            (
                "sub-account",
                "alice",
                "alice",
                api::sub_account::KEPT,
                "rent",
                "40.0000",
                400_000
            ),
            // (In the order of the keepers' SPELLINGS, not of their
            // numbers, the table's key.)
            ("holding", "carol", "alice", 3, "", "1.0000", 10_000),
            ("holding", "shop", "alice", 16, "", "2.5000", 25_000),
        ]
    );
    assert_eq!(sources[1].from.tag, rent);
}

/// `app` asks for the grant: the answer once decided, or the id of the
/// request the user is shown.
fn asks_to_read(store: &mut Store, app: &str) -> Result<String, String> {
    let (reply, out) = asks(store, app, "request_read", psio::to_pssz(&()));
    match reply {
        Ok(body) => Ok(psio::from_pssz::<String>(&body).unwrap()),
        Err(said) => {
            assert!(said.starts_with("needs-user: tokens "), "{said}");
            // The question names the app and what would be shared, in words.
            assert!(said.contains(&format!("Wallet needs your OK: @{app} wants to read, on this device: your balances; what waits for you to accept; which tokens you have accepted or rejected.")), "{said}");
            assert!(
                out.iter().any(|e| e.method == "present"),
                "the wallet's own view is brought forward"
            );
            Err(said
                .split(':')
                .nth(1)
                .unwrap()
                .trim()
                .strip_prefix("tokens ")
                .unwrap()
                .to_string())
        }
    }
}

/// Whether alice has accepted token 7, as `app` is told under its grant:
/// the node is asked for her own row, and answers `row`.
fn acceptance_told(store: &mut Store, app: &str, row: &str) -> Result<String, String> {
    broker::request(plugin, app, 710, "acceptance", psio::to_pssz(&(7u32,)));
    let mut out = host_serves(store);
    if let Some(asked) = out.iter().find(|e| e.method == "query").cloned() {
        let query = query_of(&asked);
        // Her own row, by its key, and nothing else of hers.
        assert!(
            query.contains(
                r#"address(tokenId: 7, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#
            ),
            "{query}"
        );
        assert!(
            !query.contains("mine(") && !query.contains("heldByMe("),
            "{query}"
        );
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(
                &format!(r#"{{"data":{{"address":{row},"holder":"none",{CAT}}}}}"#).into_bytes(),
            ),
        );
        out.extend(host_serves(store));
    }
    let reply = out
        .into_iter()
        .find(|e| e.in_reply_to == Some(710))
        .expect("an answer");
    if reply.method == OK {
        Ok(psio::from_pssz::<String>(&reply.body).unwrap())
    } else {
        Err(psio::from_pssz::<String>(&reply.body).unwrap())
    }
}

fn readers(store: &mut Store) -> Vec<(String, bool)> {
    let list: Connection<api::BalanceReader> = psio::from_pssz(
        &asks(store, VIEW, "readers", psio::to_pssz(&(Page::first(10),)))
            .0
            .unwrap(),
    )
    .unwrap();
    list.edges
        .into_iter()
        .map(|e| (e.node.app, e.node.allowed))
        .collect()
}

thread_local! {
    /// The plugin that asks has NO transaction open (it has 81 open otherwise).
    static NO_TRANSACTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `app`, with its transaction 81 open, asks the wallet to add alice's
/// acceptance of token 1 to it; the node says of her own row for it what
/// `row` says.
fn asks_to_accept(
    store: &mut Store,
    app: &str,
    row: &str,
) -> (Result<String, String>, Vec<Envelope>) {
    broker::request(
        plugin,
        app,
        720,
        "accept_into",
        psio::to_pssz(&(1u32, "/?back=take".to_string())),
    );
    let mut out = host_serves(store);
    if let Some(asked) = out.iter().find(|e| e.method == "query").cloned() {
        let query = query_of(&asked);
        assert!(
            query.contains(
                r#"address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#
            ),
            "{query}"
        );
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(
                &format!(r#"{{"data":{{"address":{row},"holder":"none",{CAT}}}}}"#).into_bytes(),
            ),
        );
        out.extend(host_serves(store));
    }
    // (The host takes the action the wallet adds to the app's transaction.)
    if let Some(add) = out.iter().find(|e| e.method == "tx_add_allowed").cloned() {
        broker::reply(plugin, add.request, OK, Vec::new());
        out.extend(host_serves(store));
    }
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(720))
        .unwrap_or_else(|| {
            panic!(
                "no answer: {:?}",
                out.iter()
                    .map(|e| (e.method.clone(), e.to.clone()))
                    .collect::<Vec<_>>()
            )
        })
        .clone();
    let result = if reply.method == OK {
        Ok(psio::from_pssz::<String>(&reply.body).unwrap())
    } else {
        Err(psio::from_pssz::<String>(&reply.body).unwrap())
    };
    (result, out)
}

/// ACCEPTING A TOKEN IS THE USER'S DECISION, ONCE PER TOKEN: an app that
/// asks for it is told the user has to decide; approved, the wallet adds
/// its own `accept` to the app's transaction with its word, once. A token
/// held already needs nothing and nobody; a rejected one is not asked about.
#[test]
fn an_app_asks_for_the_users_acceptance_of_a_token_and_the_user_decides_once() {
    use psibase::ServiceWrapper;
    let mut store = wallet_of_alice();
    const NOT_HELD: &str = "null";
    let nothing_added = |out: &[Envelope]| {
        assert!(
            out.iter().all(|e| !e.method.starts_with("tx_add")
                && e.method != "submit"
                && e.method != "tx_submit"),
            "{out:?}"
        )
    };

    // NOT HELD: recorded, the wallet's own view is asked for, nothing is added.
    let (reply, out) = asks_to_accept(&mut store, "shop", NOT_HELD);
    let said = reply.unwrap_err();
    assert!(
        said.starts_with("needs-user: tokens ")
            && said.contains("Wallet needs your OK: @shop wants to have you hold"),
        "{said}"
    );
    let id = said
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string();
    assert!(out.iter().any(|e| e.method == "present"));
    nothing_added(&out);
    let asked: api::Requested = psio::from_pssz(
        &asks(&mut store, VIEW, "request", psio::to_pssz(&(id.clone(),)))
            .0
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            asked.asker.as_str(),
            asked.sender.as_str(),
            asked.user.as_str(),
            asked.what.as_str(),
            asked.token,
            asked.amount.as_str(),
            asked.back.clone()
        ),
        ("shop", "shop", "alice", api::what::ACCEPT, 1, "", None)
    );
    // Asked again while it waits: the same request.
    let (again, out) = asks_to_accept(&mut store, "shop", NOT_HELD);
    assert!(again.unwrap_err().contains(&id));
    nothing_added(&out);
    // Only the wallet's own view decides; THE HOST is told where the app wants the user back, and the view is given no address.
    assert!(asks(
        &mut store,
        "shop",
        "decide",
        psio::to_pssz(&(id.clone(), true))
    )
    .0
    .is_err());
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    );
    let back: api::Back = psio::from_pssz(&reply.unwrap()).unwrap();
    assert_eq!(back.back, "");
    let told: Vec<(String, String, String)> = out
        .iter()
        .filter(|e| e.method == "dismiss_to")
        .map(|e| psio::from_pssz(&e.body).unwrap())
        .collect();
    assert_eq!(
        told,
        vec![(id.clone(), "shop".to_string(), "/?back=take".to_string())]
    );
    // ANOTHER APP is not covered by it.
    let (other, out) = asks_to_accept(&mut store, "bazaar", NOT_HELD);
    assert!(other.unwrap_err().starts_with("needs-user: tokens "));
    nothing_added(&out);
    // The app comes back with NO transaction open: refused, and the approval is not used up.
    NO_TRANSACTION.set(true);
    let before = store.clone();
    let (reply, out) = asks_to_accept(&mut store, "shop", NOT_HELD);
    let said = reply.unwrap_err();
    assert!(said.contains("has no transaction open"), "{said}");
    nothing_added(&out);
    assert_eq!(store, before);
    NO_TRANSACTION.set(false);
    // APPROVED: the wallet's own action, with its word, into the app's transaction; once.
    let (reply, out) = asks_to_accept(&mut store, "shop", NOT_HELD);
    assert_eq!(reply.as_deref(), Ok(api::accepting::ADDED));
    assert!(
        !out.iter().any(|e| e.method == "tx_add"),
        "never added without the wallet's word"
    );
    let adds: Vec<_> = out
        .iter()
        .filter(|e| e.method == "tx_add_allowed")
        .collect();
    assert_eq!(adds.len(), 1);
    let add = psio::from_pssz::<args::tx_add_allowed>(&adds[0].body).unwrap();
    assert_eq!(
        (add.handle, add.actions.len(), add.actions[0].method),
        (81, 1, method!("accept"))
    );
    assert_eq!(
        add.actions[0].data,
        tokens::Wrapper::pack().accept(1).rawData.to_vec()
    );
    assert!(
        out.iter()
            .all(|e| e.method != "submit" && e.method != "tx_submit"),
        "nothing is sent by the wallet"
    );
    // The approval is used up: asked again (still not held), the user is asked again.
    let (reply, _) = asks_to_accept(&mut store, "shop", NOT_HELD);
    let second = reply.unwrap_err();
    assert!(
        second.starts_with("needs-user: tokens ") && !second.contains(&id),
        "{second}"
    );
    // DECLINED: no, heard once, and nothing is added.
    let second = second
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string();
    asks(&mut store, VIEW, "decide", psio::to_pssz(&(second, false)))
        .0
        .unwrap();
    let (reply, out) = asks_to_accept(&mut store, "shop", NOT_HELD);
    assert_eq!(reply.as_deref(), Ok(api::accepting::DECLINED));
    nothing_added(&out);

    // HELD ALREADY: yes, with nothing added and nobody asked.
    let (reply, out) = asks_to_accept(&mut store, "shop", r#"{"amount":"0","terms":3}"#);
    assert_eq!(reply.as_deref(), Ok(api::accepting::HELD));
    nothing_added(&out);
    assert!(out.iter().all(|e| e.method != "present"));
    // REJECTED: refused in words; it is the user's to undo, and nobody is asked.
    let (reply, out) = asks_to_accept(&mut store, "shop", r#"{"amount":"250","terms":19}"#);
    let said = reply.unwrap_err();
    assert!(
        said.starts_with("you have rejected ") && !said.starts_with("needs-user"),
        "{said}"
    );
    nothing_added(&out);
    assert!(out.iter().all(|e| e.method != "present"));
    // The wallet's own view is no app: refused before anything.
    let (reply, out) = asks_to_accept(&mut store, VIEW, NOT_HELD);
    assert!(reply.is_err());
    nothing_added(&out);
}

#[test]
fn an_app_reads_the_users_balances_and_accepted_tokens_only_under_the_users_grant() {
    let mut store = wallet_of_alice();
    assert_eq!(
        (
            api::read::GRANTED,
            api::read::REFUSED,
            api::read::NOT_GRANTED,
            api::accepted::NONE,
            api::accepted::ACCEPTED,
            api::accepted::REJECTED
        ),
        (
            "granted",
            "refused",
            "not-granted",
            "none",
            "accepted",
            "rejected"
        )
    );

    // NOT GRANTED: nothing was asked, nothing is told.
    reads_are_not_granted(&mut store, "shop");
    assert!(readers(&mut store).is_empty());

    // The app asks; the user is shown the question in the wallet's own
    // view and has not decided: still nothing is told.
    let id = asks_to_read(&mut store, "shop").unwrap_err();
    let asking = the_request(&mut store, &id).expect("the request");
    assert_eq!(
        (
            asking.app.as_str(),
            asking.what.as_str(),
            asking.status.as_str()
        ),
        ("shop", api::what::BALANCES, api::decision::WAITING)
    );
    reads_are_not_granted(&mut store, "shop");
    // Asked again while it waits: the same request, not a second one.
    assert_eq!(asks_to_read(&mut store, "shop").unwrap_err(), id);
    // Only the app the user is in asks, and only the wallet's own view decides.
    assert!(asks(&mut store, VIEW, "request_read", psio::to_pssz(&()))
        .0
        .is_err());
    assert!(asks(
        &mut store,
        "shop",
        "decide",
        psio::to_pssz(&(id.clone(), true))
    )
    .0
    .is_err());

    // GRANTED: the user allows it, in the wallet's own view.
    asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    )
    .0
    .unwrap();
    assert_eq!(
        asks_to_read(&mut store, "shop").as_deref(),
        Ok(api::read::GRANTED)
    );
    assert_eq!(readers(&mut store), [("shop".to_string(), true)]);
    // Her own balances: token 1, which she holds 100.0000 of.
    let list: Connection<api::UserBalance> = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "balances_of_user",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    let rows: Vec<_> = list
        .edges
        .iter()
        .map(|e| {
            (
                e.node.token_id,
                e.node.label.as_str(),
                e.node.precision,
                e.node.balance.as_str(),
            )
        })
        .collect();
    assert_eq!(rows, [(1, "psi", 4, "100.0000")]);
    let one: api::OneBalance = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "balance_of_user",
            psio::to_pssz(&(1u32,)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert_eq!((one.units, one.text.as_str()), (1_000_000, "100.0000"));
    // (Nothing waits for her to accept: said as 0.)
    assert_eq!(
        (one.waiting, one.waiting_text.as_deref()),
        (Some(0), Some("0.0000"))
    );
    // The tokens she has accepted, and one token by its number: the three answers.
    let list: Connection<api::AcceptanceOf> = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "acceptances",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        list.edges
            .iter()
            .map(|e| (e.node.token_id, e.node.state.as_str()))
            .collect::<Vec<_>>(),
        [(1, api::accepted::ACCEPTED)]
    );
    assert_eq!(
        acceptance_told(&mut store, "shop", "null").as_deref(),
        Ok(api::accepted::NONE)
    );
    assert_eq!(
        acceptance_told(&mut store, "shop", r#"{"amount":"0","terms":3}"#).as_deref(),
        Ok(api::accepted::ACCEPTED)
    );
    assert_eq!(
        acceptance_told(&mut store, "shop", r#"{"amount":"250","terms":7}"#).as_deref(),
        Ok(api::accepted::ACCEPTED)
    );
    assert_eq!(
        acceptance_told(&mut store, "shop", r#"{"amount":"250","terms":19}"#).as_deref(),
        Ok(api::accepted::REJECTED)
    );

    // A SECOND APP is not covered by the first app's grant: it is told
    // nothing, and when it asks, the user is asked about it.
    reads_are_not_granted(&mut store, "bazaar");
    assert!(acceptance_told(&mut store, "bazaar", "null")
        .unwrap_err()
        .starts_with(NOT_GRANTED));
    let other = asks_to_read(&mut store, "bazaar").unwrap_err();
    assert_ne!(other, id);
    // ... and is REFUSED: it is told so, is not put before the user
    // again, and reads nothing.
    asks(&mut store, VIEW, "decide", psio::to_pssz(&(other, false)))
        .0
        .unwrap();
    assert_eq!(
        asks_to_read(&mut store, "bazaar").as_deref(),
        Ok(api::read::REFUSED)
    );
    reads_are_not_granted(&mut store, "bazaar");
    assert_eq!(
        readers(&mut store),
        // (In the order of the apps' SPELLINGS, not of their numbers,
        // the table's key.)
        [("bazaar".to_string(), false), ("shop".to_string(), true)]
    );
    // The first app's grant stands.
    assert!(asks(
        &mut store,
        "shop",
        "balance_of_user",
        psio::to_pssz(&(1u32,))
    )
    .0
    .is_ok());

    // REVOKED: the user has the wallet forget the app (only the wallet's
    // own view can). It reads nothing again, and asking asks the user anew.
    assert!(asks(
        &mut store,
        "shop",
        "forget_reader",
        psio::to_pssz(&("shop".to_string(),))
    )
    .0
    .is_err());
    asks(
        &mut store,
        VIEW,
        "forget_reader",
        psio::to_pssz(&("shop".to_string(),)),
    )
    .0
    .unwrap();
    reads_are_not_granted(&mut store, "shop");
    assert_eq!(readers(&mut store), [("bazaar".to_string(), false)]);
    assert!(
        asks_to_read(&mut store, "shop").is_err(),
        "the user is asked again"
    );
}

/// THE GRANT IS THE APP'S, WHICHEVER TEXT NAMES IT: an app whose name is
/// hashed is stamped by its spelling when it asks, and its row is found
/// (and forgotten) by the account's NUMBER, so the `#` text of that
/// number names the same row.
#[test]
fn a_grant_is_forgotten_by_either_text_of_the_apps_account() {
    let app = "tkbznonku";
    let number = psibase::AccountNumber::from_exact(app).unwrap();
    assert!(number.is_hashed());
    let numbered = number.to_string();
    assert_ne!(numbered, app);
    let mut store = wallet_of_alice();
    for forgotten_as in [numbered.as_str(), app] {
        let id = asks_to_read(&mut store, app).unwrap_err();
        asks(&mut store, VIEW, "decide", psio::to_pssz(&(id, true)))
            .0
            .unwrap();
        assert_eq!(readers(&mut store), [(app.to_string(), true)]);
        asks(
            &mut store,
            VIEW,
            "forget_reader",
            psio::to_pssz(&(forgotten_as.to_string(),)),
        )
        .0
        .unwrap();
        assert_eq!(
            readers(&mut store),
            [],
            "forgotten as {forgotten_as}: the app reads nothing more"
        );
        reads_are_not_granted(&mut store, app);
    }
}

/// A LIST A PERSON READS IS IN THE ORDER OF ITS ACCOUNTS' SPELLINGS: the
/// tables are keyed by the accounts' NUMBERS, and neither the order of
/// the numbers nor that of the numbers' texts (a hashed account's is
/// `#...`, before every letter) is the order a reader looks a name up in.
/// Of an account whose name is hashed between two whose names are
/// readable: what waits for the user, where a token can be paid from, and
/// the apps that read the user's balances.
// FAULT: a list in the order of its table's key (the numbers); a list in
// the order of the texts its rows hold (`#...` first).
#[test]
fn a_list_a_person_reads_is_in_the_order_of_its_accounts_spellings() {
    // By their letters: FIRST, HASHED, LAST.
    const FIRST: &str = "tkaghnhqw";
    const HASHED: &str = "tkbznonku";
    const LAST: &str = "zed";
    let number = |name: &str| psibase::AccountNumber::from_exact(name).unwrap();
    assert!(number(HASHED).is_hashed());
    assert!(!number(FIRST).is_hashed() && !number(LAST).is_hashed());
    // The text of the hashed account's number, as the rows hold it.
    let numbered = number(HASHED).to_string();
    assert!(numbered.starts_with('#'), "{numbered}");
    // The order of the three NUMBERS is not that of the spellings, nor is
    // the order of the numbers' texts: a list in either is seen here.
    let spelled = [FIRST, HASHED, LAST];
    let mut by_number = spelled;
    by_number.sort_by_key(|name| number(name).value);
    assert_ne!(by_number, spelled);
    let mut by_text = spelled.map(|name| number(name).to_string());
    by_text.sort();
    assert_ne!(by_text, spelled.map(|name| number(name).to_string()));

    // Alice's wallet: her balance, and psi held for her by each of the
    // three (a type under 16: hers to pay from).
    let token = r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;
    let row = |trustee: &str, kind: u8, amount: u64| {
        format!(
            r#"{{"node":{{"tokenId":1,"trustee":"{}","beneficiary":"alice","kind":{kind},"tag":"0","amount":"{amount}","terms":{},"orders":0,{token}}}}}"#,
            number(trustee),
            if kind == 0 { 3 } else { 2 },
        )
    };
    let rows = [
        row("alice", 0, 1_000_000),
        row(LAST, 3, 30_000),
        row(HASHED, 3, 20_000),
        row(FIRST, 3, 10_000),
    ];
    let at = SNAPSHOT.find(r#""mine":{"edges":["#).unwrap() + r#""mine":{"edges":["#.len();
    let end = at
        + SNAPSHOT[at..]
            .find(
                r#"],
    "pageInfo""#,
            )
            .expect("the end of the list");
    let mut snapshot = SNAPSHOT.to_string();
    snapshot.replace_range(at..end, &rows.join(","));
    let subscription = start();
    played::register(HASHED);
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 40,
            answer: Some(snapshot.into_bytes()),
            events: vec![],
            time: None,
        }),
    );
    sent();

    // WHAT WAITS FOR HER, one transfer of psi from each.
    block(
        subscription,
        41,
        vec![
            waits(1, LAST, "alice", 0xa3, 3),
            waits(1, HASHED, "alice", 0xa2, 2),
            waits(1, FIRST, "alice", 0xa1, 1),
        ],
    );
    assert_eq!(
        waiting_now()
            .into_iter()
            .map(|w| (w.1, w.2))
            .collect::<Vec<_>>(),
        [
            (FIRST.to_string(), "a1".to_string()),
            (numbered.clone(), "a2".to_string()),
            (LAST.to_string(), "a3".to_string()),
        ],
        "what waits, by the senders' spellings"
    );

    // WHERE PSI CAN BE PAID FROM, as an app she lets read is told.
    let mut store = Store::new();
    let id = asks_to_read(&mut store, "shop").unwrap_err();
    asks(&mut store, VIEW, "decide", psio::to_pssz(&(id, true)))
        .0
        .unwrap();
    let sources: Vec<api::Source> = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "sources_of_user",
            psio::to_pssz(&(1u32,)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        sources
            .iter()
            .map(|s| (s.what.as_str(), s.from.trustee.as_str(), s.amount.as_str()))
            .collect::<Vec<_>>(),
        [
            ("balance", "", "100.0000"),
            ("holding", FIRST, "1.0000"),
            ("holding", numbered.as_str(), "2.0000"),
            ("holding", LAST, "3.0000"),
        ],
        "the sources, by the keepers' spellings"
    );

    // THE APPS THAT READ HER BALANCES: the three, and the shop.
    for app in [LAST, HASHED, FIRST] {
        let id = asks_to_read(&mut store, app).unwrap_err();
        asks(&mut store, VIEW, "decide", psio::to_pssz(&(id, true)))
            .0
            .unwrap();
    }
    assert_eq!(
        readers(&mut store)
            .into_iter()
            .map(|(app, _)| app)
            .collect::<Vec<_>>(),
        ["shop", FIRST, HASHED, LAST],
        "the readers, by the apps' spellings"
    );
}

#[test]
fn one_users_grant_says_nothing_for_another_user_of_the_same_device() {
    let mut store = wallet_of_alice();
    let id = asks_to_read(&mut store, "shop").unwrap_err();
    asks(&mut store, VIEW, "decide", psio::to_pssz(&(id, true)))
        .0
        .unwrap();
    assert_eq!(
        asks_to_read(&mut store, "shop").as_deref(),
        Ok(api::read::GRANTED)
    );

    // The wallet is entered as bob, on a host that keeps one storage for
    // the device: alice's row is there, and is not bob's.
    broker::reset();
    played::reset();
    broker::login(plugin, "bob", "tokens", "c0ffee");
    host_serves(&mut store);
    assert!(
        store.keys().any(|(table, _)| table == "Reader"),
        "the device still holds alice's grant"
    );
    reads_are_not_granted(&mut store, "shop");
    // Bob's wallet does not list it, and cannot take it away for alice.
    assert!(readers(&mut store).is_empty());
    asks(
        &mut store,
        VIEW,
        "forget_reader",
        psio::to_pssz(&("shop".to_string(),)),
    )
    .0
    .unwrap();
    assert!(store.keys().any(|(table, _)| table == "Reader"));
    // Bob is asked for himself.
    let (reply, out) = asks(&mut store, "shop", "request_read", psio::to_pssz(&()));
    assert!(reply.unwrap_err().starts_with("needs-user: tokens "));
    assert!(out.iter().any(|e| e.method == "present"));
}

#[test]
fn a_request_says_everything_a_view_shows_and_an_unknown_id_is_the_one_refusal() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    let asking = the_request(&mut store, &id).expect("the request");
    assert_eq!(
        (asking.app.as_str(), asking.origin.as_str()),
        ("shop", "shop"),
        "who asked, and from whose view, as the broker said"
    );
    assert_eq!(
        (asking.what.as_str(), asking.status.as_str()),
        (api::what::PERMISSION, api::decision::WAITING)
    );
    assert_eq!(
        (
            asking.token_id,
            asking.token.as_str(),
            asking.each.as_str(),
            asking.total.as_str(),
            asking.days
        ),
        (1, "psi", "2", "5", 30)
    );
    assert_eq!(asking.asked_of.as_deref(), Some("alice"));
    assert_eq!(asking.decide_by, Some(asking.asked_at + api::DECIDE_WITHIN));
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert_eq!(list.edges.len(), 1);
    assert_eq!(list.edges[0].node, asking);
    // Asked again before it is decided: the same request, not another.
    assert_eq!(shop_asks_again(&mut store), id);
    // By its id, as an approval screen reads it: the same request.
    let r = by_id(&mut store, &id).unwrap();
    assert_eq!(
        (
            r.asker.as_str(),
            r.sender.as_str(),
            r.user.as_str(),
            r.what.as_str(),
            r.state.as_str()
        ),
        ("shop", "shop", "alice", "permission", "pending")
    );
    assert_eq!(
        r.standing,
        Some(api::Limits {
            each: "2".into(),
            total: "5".into(),
            days: 30
        })
    );
    // Nothing under an id: the one refusal.
    assert_eq!(by_id(&mut store, "shop-nothing").unwrap_err(), NO_REQUEST);
    // Another app's plugin does not read the requests.
    assert!(
        asks(&mut store, "bank", "request", psio::to_pssz(&(id.clone(),)))
            .0
            .is_err()
    );
    assert!(asks(
        &mut store,
        "bank",
        "decisions",
        psio::to_pssz(&(Page::first(10),))
    )
    .0
    .is_err());
}

fn shop_asks_again(store: &mut Store) -> String {
    let (reply, _) = asks(
        store,
        "shop",
        "request_permission",
        psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32)),
    );
    reply
        .unwrap_err()
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string()
}

#[test]
fn a_request_asked_of_another_account_is_refused_as_an_id_nothing_is_under() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    // The wallet is entered as bob, on a host that keeps one storage.
    broker::reset();
    played::reset();
    broker::login(plugin, "bob", "tokens", "c0ffee");
    host_serves(&mut store);
    // Nothing says whose it is, or that it is there at all: the refusal
    // is the one for an id nothing was ever asked under.
    assert_eq!(by_id(&mut store, &id).unwrap_err(), NO_REQUEST);
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(list.edges.is_empty());
    let refused = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    )
    .0
    .unwrap_err();
    assert_eq!(refused, NO_REQUEST);
    assert!(
        !store.keys().any(|(table, _)| table == "StandingRow"),
        "and nothing was given"
    );
}

#[test]
fn a_request_is_decided_at_most_once() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    // Only the wallet's own view decides: not the asker's plugin or view.
    for from in ["shop", "shop/view"] {
        assert!(
            asks(
                &mut store,
                from,
                "decide",
                psio::to_pssz(&(id.clone(), true))
            )
            .0
            .is_err(),
            "{from}"
        );
    }
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::WAITING
    );
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), false)),
    );
    reply.unwrap();
    assert!(events_of(&out).contains(&"decisions_changed"));
    assert!(out.iter().any(|e| e.method == "dismiss"));
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::DECLINED
    );
    for allow in [true, false] {
        let again = asks(
            &mut store,
            VIEW,
            "decide",
            psio::to_pssz(&(id.clone(), allow)),
        )
        .0
        .unwrap_err();
        assert!(again.starts_with("decided: "), "{again}");
    }
    let again = asks(
        &mut store,
        VIEW,
        "decide_standing",
        psio::to_pssz(&(id.clone(), "1".to_string(), "1".to_string(), 30u32)),
    )
    .0
    .unwrap_err();
    assert!(again.starts_with("decided: "), "{again}");
    assert!(
        permissions(&mut store).is_empty(),
        "declined, and it stays so"
    );
}

#[test]
fn the_limits_of_a_standing_permission_are_the_users_less_than_was_asked() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    // Asked: 2 a payment, 5 in any 30 days. Given: less of each, over more days.
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide_standing",
        psio::to_pssz(&(id.clone(), "1".to_string(), "4".to_string(), 60u32)),
    );
    reply.unwrap();
    assert!(events_of(&out).contains(&"decisions_changed"));
    let given = permissions(&mut store);
    assert_eq!(given.len(), 1);
    assert_eq!(
        (
            given[0].app.as_str(),
            given[0].each.as_str(),
            given[0].total.as_str(),
            given[0].days
        ),
        ("shop", "1.0000", "4.0000", 60)
    );
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::ALLOWED
    );
    // The app hears it, once; then the request is off the record.
    let heard: bool = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "request_permission",
            psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(heard);
    assert_eq!(the_request(&mut store, &id), None);
}

#[test]
fn the_limits_of_a_standing_permission_are_the_users_more_than_was_asked() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    // Asked: 2 a payment, 5 in any 30 days. What the app named is a
    // proposal: the user gives more a payment, more in all, over fewer
    // days, and that is what is given (the owner's flow: the limits are
    // the user's choice on the wallet's screen whatever was asked).
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide_standing",
        psio::to_pssz(&(id.clone(), "3".to_string(), "6".to_string(), 10u32)),
    );
    reply.unwrap();
    assert!(events_of(&out).contains(&"decisions_changed"));
    let given = permissions(&mut store);
    assert_eq!(given.len(), 1);
    assert_eq!(
        (
            given[0].app.as_str(),
            given[0].each.as_str(),
            given[0].total.as_str(),
            given[0].days
        ),
        ("shop", "3.0000", "6.0000", 10)
    );
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::ALLOWED
    );
    // Every record of the decided request says the limits the USER set,
    // as the Permissions list does, and not the 2 / 5 / 30 that were asked:
    // the list of what was asked, and the request by its id.
    let listed = the_request(&mut store, &id).unwrap();
    assert_eq!(
        (listed.each.as_str(), listed.total.as_str(), listed.days),
        ("3.0000", "6.0000", 10)
    );
    let decided = by_id(&mut store, &id).unwrap();
    assert_eq!(decided.state, "approved");
    assert_eq!(
        decided.standing,
        Some(api::Limits {
            each: "3.0000".into(),
            total: "6.0000".into(),
            days: 10
        })
    );
    // The app hears it, once; then the request is off the record.
    let heard: bool = psio::from_pssz(
        &asks(
            &mut store,
            "shop",
            "request_permission",
            psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(heard);
    assert_eq!(the_request(&mut store, &id), None);
}

#[test]
fn limits_the_wallet_gives_nobody_decide_nothing() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    // The wallet's own limits for ANY permission still hold: a payment of
    // nothing, a total below one payment, no days, more days than a year.
    for (each, total, days) in [
        ("0", "5", 30u32),
        ("3", "2", 30),
        ("2", "5", 0),
        ("2", "5", 367),
    ] {
        let refused = asks(
            &mut store,
            VIEW,
            "decide_standing",
            psio::to_pssz(&(id.clone(), each.to_string(), total.to_string(), days)),
        );
        assert!(refused.0.is_err(), "{each} {total} {days}");
    }
    assert!(permissions(&mut store).is_empty());
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::WAITING,
        "a refused attempt decides nothing"
    );
}

#[test]
fn the_asker_withdraws_its_own_waiting_request_and_nobody_else_does() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    for from in ["bank", VIEW] {
        let refused = asks(
            &mut store,
            from,
            "cancel_request",
            psio::to_pssz(&(id.clone(),)),
        )
        .0;
        assert!(refused.is_err(), "{from}");
    }
    let refused = asks(
        &mut store,
        "bank",
        "cancel_request",
        psio::to_pssz(&(id.clone(),)),
    )
    .0
    .unwrap_err();
    assert!(refused.starts_with("not-the-asker: "), "{refused}");
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::WAITING
    );
    let (reply, out) = asks(
        &mut store,
        "shop",
        "cancel_request",
        psio::to_pssz(&(id.clone(),)),
    );
    reply.unwrap();
    assert!(
        events_of(&out).contains(&"decisions_changed"),
        "a screen left open hears it"
    );
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::OVERTAKEN
    );
    // It can no longer be allowed.
    let late = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    )
    .0
    .unwrap_err();
    assert_eq!(
        late, NO_REQUEST,
        "withdrawn: nothing to decide under that id"
    );
    assert!(permissions(&mut store).is_empty());
    let twice = asks(
        &mut store,
        "shop",
        "cancel_request",
        psio::to_pssz(&(id.clone(),)),
    )
    .0
    .unwrap_err();
    assert!(twice.starts_with("decided: "), "{twice}");
    // Asked anew, it is another request.
    assert_ne!(shop_asks(&mut store), id);
}

#[test]
fn a_request_not_decided_in_time_is_expired_and_cannot_be_decided() {
    let mut store = wallet_of_alice();
    let id = shop_asks(&mut store);
    broker::advance(api::DECIDE_WITHIN * 1000 - 5_000);
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::WAITING,
        "until its time"
    );
    broker::advance(10_000);
    broker::request(
        plugin,
        VIEW,
        700,
        "decisions",
        psio::to_pssz(&(Page::first(10),)),
    );
    let out = host_serves(&mut store);
    assert!(
        events_of(&out).contains(&"decisions_changed"),
        "said when it is found expired"
    );
    assert_eq!(
        the_request(&mut store, &id).unwrap().status,
        api::decision::EXPIRED
    );
    for (method, body) in [
        ("decide", psio::to_pssz(&(id.clone(), true))),
        (
            "decide_standing",
            psio::to_pssz(&(id.clone(), "1".to_string(), "1".to_string(), 30u32)),
        ),
    ] {
        let late = asks(&mut store, VIEW, method, body).0.unwrap_err();
        assert_eq!(late, NO_REQUEST, "{method}");
    }
    let late = asks(
        &mut store,
        "shop",
        "cancel_request",
        psio::to_pssz(&(id.clone(),)),
    )
    .0
    .unwrap_err();
    assert!(late.starts_with("expired: "), "{late}");
    assert!(permissions(&mut store).is_empty());
    // The app may ask again: a new request.
    assert_ne!(shop_asks(&mut store), id);
}

// ---------------------------------------------------------------------
// What a custodian would do with the user's deposit, and what it holds.

/// Asks `custody` as `from` and returns what the plugin sent because of it.
fn asks_custody(from: &str, request: u64, token: u32, custodian: &str, kind: u8) -> Vec<Envelope> {
    broker::request(
        plugin,
        from,
        request,
        "custody",
        psio::to_pssz(&(token, custodian.to_string(), kind)),
    );
    sent()
}

/// The node's answer to the custody query, stamped with a block.
fn custody_answer(offer: &str, escrow: &str, token: &str, block: u32) -> Vec<u8> {
    let body = format!(r#"{{"data":{{"offer":{offer},"address":{escrow},"token":{token}}}}}"#)
        .into_bytes();
    psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
        body,
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: block,
            id: "ab".repeat(32),
        }),
    })
}

/// One `custody` of the wallet's own view, answered by the node as given.
fn custody_of(
    request: u64,
    offer: &str,
    escrow: &str,
    token: &str,
) -> Result<api::CustodyTerms, String> {
    let asked = one(asks_custody(VIEW, request, 1, "bank", 16), "read");
    broker::reply(
        plugin,
        asked.request,
        OK,
        custody_answer(offer, escrow, token, 77),
    );
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read" && e.method != "submit"),
        "one read and nothing else: {out:?}"
    );
    let reply = out
        .into_iter()
        .find(|e| e.in_reply_to == Some(request))
        .expect("an answer");
    match reply.method.as_str() {
        OK => Ok(psio::from_pssz(&reply.body).unwrap()),
        _ => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
    }
}

const PSI: &str = r#"{"precision":4}"#;

#[test]
fn the_wallets_view_reads_a_custodians_terms_and_what_it_holds_in_one_stamped_read() {
    let subscription = start();
    answer(subscription, 40);
    // ONE read, of three keys: the custodian's offer for the type, the
    // escrow without a tag it holds for the user, the token's precision.
    let asked = one(asks_custody(VIEW, 51, 1, "bank", 16), "read");
    assert_eq!(asked.to, HOST);
    let text = String::from_utf8(
        psio::from_pssz::<args::read>(&asked.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap();
    assert!(
        text.contains(r#"offer(tokenId: 1, account: "bank", kind: 16)"#),
        "{text}"
    );
    assert!(
        text.contains(
            r#"address(tokenId: 1, trustee: "bank", beneficiary: "alice", kind: 16, tag: "0")"#
        ),
        "{text}"
    );
    assert!(text.contains("token(tokenId: 1)"), "{text}");
    // No escrow yet: the terms are the offer's (either party withdraws, in
    // part), and nothing is held. Stamped with the block it was read at.
    broker::reply(
        plugin,
        asked.request,
        OK,
        custody_answer("3", "null", PSI, 77),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(51))
        .expect("the terms");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    let terms: api::CustodyTerms = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        terms,
        api::CustodyTerms {
            takes_deposits: true,
            withdrawable: true,
            whole_only: false,
            opened: false,
            held: "0.0000".into(),
            block: 77,
            frozen: false
        }
    );
}

#[test]
fn an_escrow_that_exists_has_its_own_terms_whatever_its_custodian_offers_now() {
    let subscription = start();
    answer(subscription, 40);
    // The offer says either party withdraws, in part; the escrow was
    // opened for its trustee alone to take, all at once: ITS terms are the
    // terms. (Its beneficiary's own deposit always lands.)
    let terms = custody_of(52, "3", r#"{"amount":"12500","terms":65,"orders":0}"#, PSI).unwrap();
    assert_eq!(
        terms,
        api::CustodyTerms {
            takes_deposits: true,
            withdrawable: false,
            whole_only: true,
            opened: true,
            held: "1.2500".into(),
            block: 77,
            frozen: false
        }
    );
    // An escrow its trustee opened with no offer, with nothing in it, and
    // no offer now: opened, the user's deposit lands, the user may take
    // back, in part.
    let terms = custody_of(53, "null", r#"{"amount":"0","terms":3,"orders":0}"#, PSI).unwrap();
    assert_eq!(
        terms,
        api::CustodyTerms {
            takes_deposits: true,
            withdrawable: true,
            whole_only: false,
            opened: true,
            held: "0.0000".into(),
            block: 77,
            frozen: false
        }
    );
    // Frozen by the token's issuer: nothing goes in, and it says so.
    let terms = custody_of(56, "3", r#"{"amount":"12500","terms":3,"orders":4}"#, PSI).unwrap();
    assert_eq!(
        terms,
        api::CustodyTerms {
            takes_deposits: false,
            withdrawable: true,
            whole_only: false,
            opened: true,
            held: "1.2500".into(),
            block: 77,
            frozen: true
        }
    );
    // Neither an offer nor an escrow: nothing can be deposited, nothing is held.
    let terms = custody_of(54, "null", "null", PSI).unwrap();
    assert_eq!(
        terms,
        api::CustodyTerms {
            held: "0.0000".into(),
            block: 77,
            ..Default::default()
        }
    );
    // A token the service does not have is said, not answered as zeros.
    assert!(custody_of(55, "null", "null", "null")
        .unwrap_err()
        .contains("no such token"));
}

#[test]
fn custody_is_refused_in_words_before_anything_is_asked_of_the_node() {
    let subscription = start();
    answer(subscription, 40);
    // A type of the service's own (below 16), the user as their own
    // custodian, what is no account's name: nothing is read.
    for (request, custodian, kind, why) in [
        (
            61u64,
            "bank",
            2u8,
            "not a kind a custodian holds deposits under",
        ),
        (62, "alice", 16, "not its own custodian"),
        (63, "Not A Name", 16, ""),
    ] {
        let out = asks_custody(VIEW, request, 1, custodian, kind);
        assert!(
            out.iter()
                .all(|e| e.method != "read" && e.method != "query"),
            "{custodian} {kind}: {out:?}"
        );
        let reply = out.iter().find(|e| e.in_reply_to == Some(request)).unwrap();
        assert_eq!(reply.method, ERROR, "{custodian} {kind}");
        let said = psio::from_pssz::<String>(&reply.body).unwrap();
        assert!(said.contains(why), "{said}");
    }
    // Another app's plugin: what a custodian holds for the user is the
    // user's own to know, in the wallet's own view.
    let out = asks_custody("shop", 64, 1, "bank", 16);
    assert!(
        out.iter()
            .all(|e| e.method != "read" && e.method != "query" && e.method != "present"),
        "{out:?}"
    );
    let reply = out.iter().find(|e| e.in_reply_to == Some(64)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body)
        .unwrap()
        .contains("shop may not"));
}

/// The host fails the `read` the plugin has just asked for the call
/// `request` (as a host that has no such method would): the call fails
/// with the host's words, and the query is not asked again plainly.
///
/// The fault this catches, of each read it is used for: the failure of
/// the read swallowed and the same query asked again as a plain `query`,
/// whose answer says no block (a host at fault, or a node that refused,
/// would then be answered for as if nothing had happened).
#[track_caller]
fn a_failed_read_fails_the_call(request: u64, out: Vec<Envelope>, of: &str) {
    let asked = one(out, "read");
    assert!(query_of(&asked).contains(of), "{}", query_of(&asked));
    broker::reply(
        plugin,
        asked.request,
        ERROR,
        psio::to_pssz(&psibase_client_plugin::Error::unknown_method("read").to_string()),
    );
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read"),
        "nothing is asked in place of the read that failed: {out:?}"
    );
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(request))
        .expect("the call is answered");
    assert_eq!(reply.method, ERROR);
    let said = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(said.contains("no such method: read"), "{said}");
}

#[test]
fn custody_whose_read_the_host_fails_is_the_calls_failure_and_nothing_is_asked_plainly() {
    let subscription = start();
    answer(subscription, 40);
    a_failed_read_fails_the_call(
        71,
        asks_custody(VIEW, 71, 1, "bank", 16),
        r#"offer(tokenId: 1, account: "bank", kind: 16)"#,
    );
}

/// A list's rows past the wallet's tables (`balances` after a cursor).
#[test]
fn a_page_past_the_tables_whose_read_the_host_fails_is_the_calls_failure_and_nothing_is_asked_plainly(
) {
    let subscription = start();
    answer(subscription, 40);
    let next = Page::after(10, "n:0:1/alice/0/0".to_string());
    broker::request(plugin, VIEW, 72, "balances", psio::to_pssz(&(next,)));
    a_failed_read_fails_the_call(
        72,
        sent(),
        r#"mine(user: "alice", first: 10, after: "1/alice/0/0")"#,
    );
}

#[test]
fn the_sub_accounts_of_a_token_whose_read_the_host_fails_are_the_calls_failure_and_nothing_is_asked_plainly(
) {
    let subscription = start();
    answer(subscription, 40);
    broker::request(
        plugin,
        VIEW,
        73,
        "sub_accounts_of",
        psio::to_pssz(&(1u32, Page::first(10))),
    );
    a_failed_read_fails_the_call(
        73,
        sent(),
        r#"mine(user: "alice", tokenId: 1, trustee: "alice""#,
    );
}

#[test]
fn what_an_app_holds_whose_read_the_host_fails_is_the_calls_failure_and_nothing_is_asked_plainly() {
    let subscription = start();
    answer(subscription, 40);
    broker::request(
        plugin,
        "shop",
        74,
        "held_by_app",
        psio::to_pssz(&(1u32, Page::first(10))),
    );
    a_failed_read_fails_the_call(
        74,
        sent(),
        r#"mine(user: "alice", tokenId: 1, trustee: "shop""#,
    );
}

// ---------------------------------------------------------------------
// The display-ready answers: said from what the plugin holds, the same
// for every view. (Their words, case by case: tests/view_cases.rs.)

fn form_of(draft: &api::Draft) -> api::Form {
    call("form", psio::to_pssz(&(draft.clone(),))).unwrap()
}

#[test]
fn the_first_screen_the_accounts_and_the_liveness_are_said_from_what_the_plugin_holds() {
    let subscription = start();
    // The wait for a silence is ONE sleep of the host's clock, started by
    // the first news; nothing is asked of the node for it.
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 40,
            answer: Some(SNAPSHOT.as_bytes().to_vec()),
            events: vec![],
            time: None,
        }),
    );
    let out = played::sent_where_every_name_is_registered(plugin);
    assert_eq!(
        out.iter()
            .filter(|e| e.to == HOST && silence_wait(e))
            .count(),
        1
    );
    // Told once, when its state changed (starting to live): not with every block.
    let told = one(out, "liveness_changed");
    let (live,): (api::Liveness,) = psio::from_pssz(&told.body).unwrap();
    assert_eq!(
        (
            live.state.as_str(),
            live.label.as_str(),
            live.head,
            live.block
        ),
        (api::live::LIVE, "Live", 40, 40)
    );
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 41,
            answer: None,
            events: vec![],
            time: None,
        }),
    );
    let out = played::sent_where_every_name_is_registered(plugin);
    assert!(
        out.iter()
            .all(|e| e.method != "liveness_changed" && e.method != "sleep"),
        "{out:?}"
    );

    let home: api::Home = call("home", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (
            home.user.as_str(),
            home.title.as_str(),
            home.waiting.as_str(),
            home.banner.as_str()
        ),
        ("alice", "1 token", "Nothing is waiting for you", "")
    );
    assert_eq!(home.liveness.state, api::live::LIVE);
    assert!(
        home.liveness
            .text
            .starts_with("Live · head block 41 · heard "),
        "{}",
        home.liveness.text
    );
    let live: api::Liveness = call("liveness", psio::to_pssz(&())).unwrap();
    assert_eq!(live.text, home.liveness.text);

    let rows: Connection<api::AccountRow> =
        call("accounts", psio::to_pssz(&(0u32, Page::first(10)))).unwrap();
    assert_eq!(rows.edges.len(), 1);
    let row = &rows.edges[0].node;
    assert_eq!(
        (
            row.group.as_str(),
            row.route.as_str(),
            row.shown.what.as_str(),
            row.shown.amount.as_str()
        ),
        ("Yours", "/token/1/alice/0", "psi", "100.0000 psi")
    );
    assert_eq!(row.shown.detail, "Arrives after you accept");
    assert_eq!(
        row.shown
            .actions
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        ["Send", "New account"]
    );
    assert!(row.spendable);

    // bob sends alice 2.5 that waits: the first screen says so, and the
    // row has its words and what can be done to it.
    let (alice, bob) = (account("alice"), account("bob"));
    let waits = Event::Transferred {
        token: 1,
        seq: (1_800_000_000 << 32) | 2,
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr {
            trustee: bob,
            beneficiary: alice,
            kind: 1,
            tag: 0xa7,
        },
        amount: 25000,
        to_terms: tokens_core::terms::WAITING,
        flags: 0,
        memo: "for @carol".into(),
        data: vec![],
        by: bob,
    };
    block(subscription, 42, vec![waits]);
    let home: api::Home = call("home", psio::to_pssz(&())).unwrap();
    assert_eq!(
        (
            home.waiting.as_str(),
            home.banner.as_str(),
            home.banner_memo.as_str(),
            home.banner_token
        ),
        (
            "1 transfer waiting for you",
            "@bob sent you 2.5000 psi",
            "for @carol",
            1
        )
    );
    assert_eq!(
        home.names,
        ["bob"],
        "the sender is a name; what the memo says is not"
    );
    let rows: Connection<api::WaitingRow> =
        call("waiting_rows", psio::to_pssz(&(Page::first(10), false))).unwrap();
    let shown = &rows.edges[0].node.shown;
    assert_eq!(
        (
            shown.what.as_str(),
            shown.amount.as_str(),
            shown.names.clone()
        ),
        ("@bob sent you", "2.5000 psi", vec!["bob".to_string()])
    );
    // She holds some psi already: accepting is not a first agreement; and
    // no remembered choice is offered unless the view asks for it.
    assert_eq!(
        shown
            .actions
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        ["Accept", "Decline"]
    );
    let rows: Connection<api::WaitingRow> =
        call("waiting_rows", psio::to_pssz(&(Page::first(10), true))).unwrap();
    assert_eq!(
        rows.edges[0].node.shown.actions.last().unwrap().label,
        "Always accept psi"
    );
    let accounts: Connection<api::AccountRow> =
        call("accounts", psio::to_pssz(&(0u32, Page::first(10)))).unwrap();
    assert_eq!(
        accounts.edges[0].node.shown.status,
        "2.5000 waiting for you"
    );

    // Another app's view is given none of it.
    for method in [
        "home",
        "accounts",
        "waiting_rows",
        "form",
        "place",
        "activity",
    ] {
        let body = match method {
            "home" => psio::to_pssz(&()),
            "accounts" => psio::to_pssz(&(0u32, Page::first(10))),
            "waiting_rows" => psio::to_pssz(&(Page::first(10), false)),
            "activity" => psio::to_pssz(&(0u32, Option::<api::Address>::None, Page::first(10))),
            _ => psio::to_pssz(&(api::Draft::of(api::draft::SEND),)),
        };
        broker::request(plugin, "shop/view", 950, method, body);
        let reply = sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(950))
            .unwrap();
        assert_eq!(reply.method, ERROR, "{method}");
    }
}

#[test]
fn a_send_link_keeps_a_full_length_name_and_sends_to_the_account_stored_under_it() {
    let subscription = start();
    answer(subscription, 40);
    let name = "abcdefghijklmnopqrstuvwx";
    let link = tokens_client_plugin::show::link(
        "/send",
        &format!("to={name}&token=1&amount=5"),
        "psibase.localhost:8080",
    );
    assert_eq!(link.draft.account, name);
    let form = form_of(&link.draft);
    assert!(form.ready, "{form:?}");
    let body = psio::to_pssz(&(link.draft,));

    // The host is asked whose the typed name is before anything is signed
    // (here every typed name is registered: tests/played; a name nothing
    // is stored under is tests/long_names.rs), and the transfer is to the
    // account it answers: the name's hashed number.
    assert!(psibase::AccountNumber::new(account(name)).is_hashed());
    broker::request(plugin, VIEW, 32, "place", body);
    let submit = one(sent(), "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!((actions.len(), actions[0].method), (1, method!("transfer")));
    let to = tokens::Address::own(psibase::AccountNumber::new(account(name)));
    let packed = psio::to_pssz(&to);
    assert!(
        actions[0]
            .data
            .windows(packed.len())
            .any(|bytes| bytes == packed),
        "the transfer is to the typed account"
    );
}

#[test]
fn a_form_says_what_is_wrong_and_place_does_what_a_ready_one_says() {
    let subscription = start();
    answer(subscription, 40);
    // ".5" of the network's token (a send that names none), to bob.
    let draft = api::Draft {
        account: "bob".into(),
        amount: ".5".into(),
        memo: "lunch".into(),
        ..api::Draft::of(api::draft::SEND)
    };
    let form = form_of(&draft);
    assert!(form.ready, "{form:?}");
    assert_eq!(
        (
            form.draft.token,
            form.draft.amount.as_str(),
            form.action.as_str(),
            form.done.as_str()
        ),
        (1, "0.5000", "Send", "Sent")
    );
    assert_eq!(
        form.fields
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        ["To", "Amount", "Token", "Memo (optional)"]
    );
    assert_eq!(form.fields[1].unit, "psi");
    assert_eq!(
        form.fields[2]
            .choices
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["psi · 100.0000"],
        "what there is to send"
    );
    assert!(
        form.offers.is_empty(),
        "nothing is offered to be remembered"
    );
    // More than there is, a comma that groups nothing, her own account: said.
    assert_eq!(
        form_of(&api::Draft {
            amount: "5000".into(),
            ..draft.clone()
        })
        .fields[1]
            .problem,
        "You have 100.0000 as of block 40."
    );
    assert_eq!(
        form_of(&api::Draft {
            amount: "1,5".into(),
            ..draft.clone()
        })
        .fields[1]
            .problem,
        "A comma only groups thousands here: write 1,000.5 or 1000.5."
    );
    assert_eq!(
        form_of(&api::Draft {
            account: "alice".into(),
            ..draft.clone()
        })
        .fields[0]
            .problem,
        "That is your own account."
    );

    // Placed: the one transaction of `send`, and a receipt in words.
    broker::request(plugin, VIEW, 31, "place", psio::to_pssz(&(draft.clone(),)));
    let submit = one(sent(), "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!((actions.len(), actions[0].method), (1, method!("transfer")));
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xab; 32]),
            block: None,
            answers: None,
        }),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(31))
        .unwrap();
    assert_eq!(reply.method, OK);
    let receipt: api::Receipt = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        receipt.text.as_deref(),
        Some("Sent 0.5000 psi to @bob: applied")
    );
    assert_eq!(receipt.names, Some(vec!["bob".to_string()]));

    // What is not ready is refused in the form's words and nothing is sent.
    for (wrong, why) in [
        (
            api::Draft {
                amount: "1,5".into(),
                ..draft.clone()
            },
            "Amount: A comma only groups thousands here: write 1,000.5 or 1000.5.",
        ),
        (
            api::Draft {
                amount: "0".into(),
                ..draft.clone()
            },
            "Amount: Enter more than zero.",
        ),
        (
            api::Draft {
                account: String::new(),
                ..draft.clone()
            },
            "To is missing.",
        ),
        (
            api::Draft::of("teleport"),
            "There is no form called \"teleport\".",
        ),
    ] {
        broker::request(plugin, VIEW, 32, "place", psio::to_pssz(&(wrong,)));
        let out = sent();
        assert!(out.iter().all(|e| e.method != "submit"), "{why}");
        let reply = out.iter().find(|e| e.in_reply_to == Some(32)).unwrap();
        assert_eq!(
            (
                reply.method.as_str(),
                psio::from_pssz::<String>(&reply.body).unwrap().as_str()
            ),
            (ERROR, why)
        );
    }
    // A WORD TYPED AS A TAG IS REFUSED where the address is not a
    // sub-account of the user's own: it is not turned into the number it
    // is the code of, and nothing is sent. (A withdrawal from a keeper:
    // the form's tag field says so. A waiting transfer's row: its tag is
    // a number.)
    for (wrong, why) in [
        (
            api::Draft {
                account: "exchange".into(),
                type_text: "20".into(),
                tag: "Demo".into(),
                amount: "1".into(),
                token: 1,
                ..api::Draft::of(api::draft::WITHDRAW)
            },
            format!("Tag: {}", api::TAG_IS_NOT_A_WORD),
        ),
        (
            api::Draft {
                account: "bob".into(),
                tag: "demo".into(),
                token: 1,
                ..api::Draft::of(api::draft::ACCEPT)
            },
            api::TAG_IS_NOT_A_WORD.to_string(),
        ),
    ] {
        broker::request(plugin, VIEW, 34, "place", psio::to_pssz(&(wrong,)));
        let out = sent();
        assert!(out.iter().all(|e| e.method != "submit"), "{why}: {out:?}");
        let reply = out.iter().find(|e| e.in_reply_to == Some(34)).unwrap();
        assert_eq!(
            (
                reply.method.as_str(),
                psio::from_pssz::<String>(&reply.body).unwrap()
            ),
            (ERROR, why)
        );
    }
    // The old commands refuse an amount in the same words.
    let send = psio::to_pssz(&(
        1u32,
        "bob".to_string(),
        "five".to_string(),
        String::new(),
        false,
    ));
    assert_eq!(
        call::<api::Receipt>("send", send).unwrap_err(),
        "Enter a number with at most 4 decimal places."
    );
    // And every one of them says what it did.
    broker::request(
        plugin,
        VIEW,
        33,
        "burn",
        psio::to_pssz(&(1u32, "1".to_string(), String::new())),
    );
    let submit = one(sent(), "submit");
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xcd; 32]),
            block: None,
            answers: None,
        }),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(33))
        .unwrap();
    assert!(psio::from_pssz::<api::Receipt>(&reply.body)
        .unwrap()
        .text
        .unwrap()
        .starts_with("Burned 1.0000 psi: applied"));

    // An amount as typed, and an address of the wallet's, are read by the plugin.
    let typed: api::Typed = call("amount_typed", psio::to_pssz(&(".1".to_string(), 1u32))).unwrap();
    assert_eq!(
        (
            typed.amount.as_str(),
            typed.units.as_str(),
            typed.problem.as_str()
        ),
        ("0.1000", "1000", "")
    );
    let typed: api::Typed =
        call("amount_typed", psio::to_pssz(&("1,5".to_string(), 0u32))).unwrap();
    assert_eq!(
        typed.problem,
        "A comma only groups thousands here: write 1,000.5 or 1000.5."
    );
    let linked: api::Linked = call(
        "link",
        psio::to_pssz(&(
            "/send".to_string(),
            "to=bob&amount=.1&token=1".to_string(),
            String::new(),
        )),
    )
    .unwrap();
    assert_eq!(
        (
            linked.what.as_str(),
            linked.draft.account.as_str(),
            linked.draft.amount.as_str(),
            linked.draft.token
        ),
        (api::link::SEND, "bob", "0.1", 1)
    );
    let address: String = call("link_to", psio::to_pssz(&(linked.draft,))).unwrap();
    assert_eq!(address, "/send?to=bob&token=1&amount=0.1");
}

#[test]
fn activity_is_sentences_and_a_movement_of_the_fuel_is_one_of_them() {
    let subscription = start();
    answer(subscription, 40);
    // (As the service answers: newest first, each entry by its number, a
    // movement as `transfer` with its two addresses; an entry that is no
    // movement, a change of a token alice issues, is no row. And WHO
    // BILLS, beside the page: this network names `fuel`, not the base's
    // `vserver`. The wallet names no account: a movement is the fuel's by
    // the account the page's own answer names.)
    let history = r#"{"data":{"history":{"edges":[
      {"cursor":"7669584326409289730","node":{"seq":"7669584326409289730","transfer":{"time":"2026-12-03T10:00:02Z","tokenId":1,"from":{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"},"to":{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"},"amount":"12340000","flags":0,"memo":"thanks @mallory","by":"bob","waited":null}}},
      {"cursor":"7669584326409289729","node":{"seq":"7669584326409289729","transfer":null}},
      {"cursor":"7669584326409289728","node":{"seq":"7669584326409289728","transfer":{"time":"2026-12-03T10:00:02Z","tokenId":1,"from":{"trustee":"fuel","beneficiary":"alice","kind":31,"tag":"0"},"to":{"trustee":"fuel","beneficiary":"fuel","kind":0,"tag":"0"},"amount":"100","flags":0,"memo":"","by":"fuel","waited":null}}},
      {"cursor":"7669584322114322432","node":{"seq":"7669584322114322432","transfer":{"time":"2026-12-03T10:00:01Z","tokenId":1,"from":{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"},"to":{"trustee":"exchange","beneficiary":"alice","kind":16,"tag":"0"},"amount":"1250000","flags":0,"memo":"to trade","by":"alice","waited":null}}}
    ],"pageInfo":{"hasPreviousPage":false,"endCursor":"7669584322114322432"}},"billingService":"fuel","headBlock":40}}"#;
    let read =
        |request: u64, address: Option<api::Address>| -> (String, Connection<api::ActivityRow>) {
            broker::request(
                plugin,
                VIEW,
                request,
                "activity",
                psio::to_pssz(&(0u32, address, Page::first(10))),
            );
            let asked = one(sent(), "read_at");
            let query = String::from_utf8(
                psio::from_pssz::<args::read_at>(&asked.body)
                    .unwrap()
                    .request
                    .body,
            )
            .unwrap();
            let answer = psibase_client_plugin::stamp::Stamped {
                body: history.as_bytes().to_vec(),
                block: Some(psibase_client_plugin::stamp::Stamp {
                    number: 40,
                    id: "ab".repeat(32),
                }),
            };
            broker::reply(plugin, asked.request, OK, psio::to_pssz(&answer));
            let reply = sent()
                .into_iter()
                .find(|e| e.in_reply_to == Some(request))
                .unwrap();
            assert_eq!(
                reply.method,
                OK,
                "{:?}",
                psio::from_pssz::<String>(&reply.body)
            );
            (query, psio::from_pssz(&reply.body).unwrap())
        };
    // Of every token at once, newest first. THE SERVICE IS ASKED WITH NO
    // FILTER, AND NOTHING IS LEFT OUT OF THE PAGE READ: what the billing
    // service did with the user's own fuel (the third entry of the page)
    // is a row as any other. (The fault this catches: a page that draws
    // fewer rows than the service answered, the fuel's own left out.)
    let (query, rows) = read(960, None);
    assert!(
        query.contains("history(user: \"alice\", last: 10)")
            && !query.contains("tokenId:")
            && !query.contains("without"),
        "{query}"
    );
    let said: Vec<(&str, &str, &str, &str)> = rows
        .edges
        .iter()
        .map(|e| {
            (
                e.node.title.as_str(),
                e.node.sign.as_str(),
                e.node.amount.as_str(),
                e.node.memo.as_str(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                "Received from @bob",
                "+",
                "1,234.0000 psi",
                "thanks @mallory"
            ),
            (
                "@fuel took your fuel into your credit with it",
                "",
                "0.0100 psi",
                ""
            ),
            (
                "Deposited with @exchange",
                "\u{2212}",
                "125.0000 psi",
                "to trade"
            )
        ]
    );
    assert_eq!(
        rows.edges[0].node.names,
        ["bob"],
        "a memo is never searched for names"
    );
    assert_eq!(
        (
            rows.edges[0].node.day.as_str(),
            rows.edges[0].node.clock.as_str()
        ),
        ("2026-12-03", "10:00:02")
    );
    // A ROW HAS ITS TRANSFER'S NUMBER, every digit (it is above 2^53), and
    // its cursor is that number's digits.
    assert_eq!(
        rows.edges
            .iter()
            .map(|e| (e.node.activity.seq, e.cursor.as_str()))
            .collect::<Vec<_>>(),
        [
            (7669584326409289730, "7669584326409289730"),
            (7669584326409289728, "7669584326409289728"),
            (7669584322114322432, "7669584322114322432")
        ]
    );
    assert!(!rows.page_info.has_next_page);
    // One account's, of every token: the rows of the page that touch it.
    let (query, rows) = read(962, Some(api::Address::held("exchange", "alice", 16)));
    assert!(!query.contains("address:"), "{query}");
    assert_eq!(
        rows.edges
            .iter()
            .map(|e| e.node.title.as_str())
            .collect::<Vec<_>>(),
        ["Deposited with @exchange"]
    );
    let (_, rows) = read(963, Some(api::Address::own("alice")));
    assert_eq!(rows.edges.len(), 2);
    // One account's, of ONE token: the user's history of that token is
    // asked, with the user's session (the view keeps the address's rows).
    broker::request(
        plugin,
        VIEW,
        964,
        "activity",
        psio::to_pssz(&(
            1u32,
            Some(api::Address::held("exchange", "alice", 16)),
            Page::first(10),
        )),
    );
    let asked = one(sent(), "read_at");
    let query = String::from_utf8(
        psio::from_pssz::<args::read_at>(&asked.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap();
    assert!(
        query.contains(r#"history(user: "alice", last: 10, tokenId: 1)"#)
            && !query.contains("address"),
        "{query}"
    );
    // WHAT THE SERVICE REFUSES IS REFUSED: no other query is made in its
    // place.
    let refusal = psibase_client_plugin::stamp::Stamped {
        body: br#"{"errors":[{"message":"permission denied: 'alice' must authorize your app to make this query."}]}"#
            .to_vec(),
        block: None,
    };
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&refusal));
    let after = sent();
    assert!(
        after
            .iter()
            .all(|e| e.method != "read_at" && e.method != "query"),
        "another query was made after the refusal"
    );
    let reply = after
        .into_iter()
        .find(|e| e.in_reply_to == Some(964))
        .unwrap();
    assert_ne!(reply.method, OK);
    assert!(
        psio::from_pssz::<String>(&reply.body)
            .unwrap_or_default()
            .contains("permission denied"),
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    // And answered, it is the address's own movements as the service
    // gave them.
    broker::request(
        plugin,
        VIEW,
        965,
        "activity",
        psio::to_pssz(&(
            1u32,
            Some(api::Address::held("exchange", "alice", 16)),
            Page::first(10),
        )),
    );
    let asked = one(sent(), "read_at");
    let answer = psibase_client_plugin::stamp::Stamped {
        body: history.as_bytes().to_vec(),
        block: None,
    };
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&answer));
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(965))
        .unwrap();
    let rows: Connection<api::ActivityRow> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        rows.edges
            .iter()
            .map(|e| e.node.title.as_str())
            .collect::<Vec<_>>(),
        ["Deposited with @exchange"]
    );
}

#[test]
fn what_is_listed_and_what_can_be_sent_is_the_plugins_to_say() {
    // (The page's rule, ui/src/lib/wallet.ts: listed are the tokens the
    // user has some of or chose to accept; a balance row that only refuses
    // a token, or holds nothing, is not one of theirs; only what they have
    // some of is offered to send.)
    let subscription = start();
    // (An own balance's row: what it holds, and its arrival bits.)
    let holding = |id: u32, own: &str, state: tokens_core::State, name: &str| {
        let terms = tokens_core::terms::OWN | state.bits();
        // (As the node answers: a name's text, or null while unnamed.)
        let name = match name {
            "" => "null".to_string(),
            name => format!("\"{name}\""),
        };
        format!(
            r#"{{"node":{{"tokenId":{id},"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"{own}","terms":{terms},"orders":0,
            "token":{{"id":{id},"precision":4,"flags":0,"issuer":"alice","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":{name}}}}}}}"#
        )
    };
    let (ask, accept, reject) = (
        tokens_core::State::Ask,
        tokens_core::State::Accept,
        tokens_core::State::Reject,
    );
    let snapshot = format!(
        r#"{{"data":{{"mine":{{"edges":[{},{},{},{}],"pageInfo":{{"hasNextPage":false}}}},
        "heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
        holding(1, "50000", ask, "cfe"),
        holding(2, "0", accept, ""),
        holding(3, "0", ask, "tea"),
        holding(4, "0", reject, "nop"),
    );
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 40,
            answer: Some(snapshot.into_bytes()),
            events: vec![],
            time: None,
        }),
    );
    sent();
    let rows: Connection<api::AccountRow> =
        call("accounts", psio::to_pssz(&(0u32, Page::first(10)))).unwrap();
    let listed: Vec<(u32, &str, bool)> = rows
        .edges
        .iter()
        .map(|e| {
            (
                e.node.token.id,
                e.node.token_name.as_str(),
                e.node.spendable,
            )
        })
        .collect();
    assert_eq!(listed, [(1, "alice.cfe", true), (2, "alice.#2", false)]);
    assert_eq!(
        rows.edges[1].node.shown.detail,
        "Goes straight into your balance"
    );
    assert!(
        rows.edges[1].node.shown.actions.is_empty(),
        "nothing to send of what there is none of"
    );
    let home: api::Home = call("home", psio::to_pssz(&())).unwrap();
    assert_eq!(home.title, "2 tokens");
    let form = form_of(&api::Draft::of(api::draft::SEND));
    let token = form.fields.iter().find(|f| f.name == "token").unwrap();
    assert_eq!(
        token
            .choices
            .iter()
            .map(|c| (c.value.as_str(), c.label.as_str()))
            .collect::<Vec<_>>(),
        [("alice.cfe", "alice.cfe · 5.0000")]
    );
    // A send that names no token: of the ONE token the user has some of
    // (never of token 1 because it is token 1).
    assert_eq!(
        (token.value.as_str(), token.optional, form.draft.token),
        ("alice.cfe", false, 1)
    );
    // One token asked for by its number is shown whatever it holds.
    let rows: Connection<api::AccountRow> =
        call("accounts", psio::to_pssz(&(4u32, Page::first(10)))).unwrap();
    assert_eq!(
        (rows.edges.len(), rows.edges[0].node.shown.detail.as_str()),
        (1, "Refused: a transfer to you fails")
    );
}

/// `place` of a draft: the request's number is `request`. What was sent.
fn place(request: u64, draft: &api::Draft) -> Vec<Envelope> {
    broker::request(
        plugin,
        VIEW,
        request,
        "place",
        psio::to_pssz(&(draft.clone(),)),
    );
    sent()
}

/// The token whose icon these tests set: number 7, which alice issues
/// (`CAT`, "alice.cat"). The wallet's tables do not hold it.
const OWN: u32 = 7;

/// The node's answer about one token.
fn token_answer(token: &str) -> Vec<u8> {
    psio::to_pssz(&format!(r#"{{"data":{{{token}}}}}"#).into_bytes())
}

/// A command about token 7 up to what it does once the node has said
/// what the token is (`token`: the node's record of it).
fn about_own_token(request: u64, method: &str, args: Vec<u8>, token: &str) -> Vec<Envelope> {
    broker::request(plugin, VIEW, request, method, args);
    let asked = one(sent(), "query");
    assert!(
        query_of(&asked).contains("token(tokenId: 7)"),
        "{}",
        query_of(&asked)
    );
    broker::reply(plugin, asked.request, OK, token_answer(token));
    sent()
}

/// A command that asks another app's plugin before its own transaction:
/// the icon of alice's token 7 is set, three bytes of a PNG.
fn set_icon(request: u64) -> Vec<Envelope> {
    about_own_token(
        request,
        "set_icon",
        psio::to_pssz(&(OWN, ICON.to_vec(), "image/png".to_string())),
        CAT,
    )
}

/// The image `set_icon` is given in these tests.
const ICON: [u8; 3] = [1, 2, 3];

/// What the Files app answers about the wallet's room in the user's files.
fn room(granted: bool) -> Vec<u8> {
    psio::to_pssz(&ipfs_client_api::apps::Usage {
        granted,
        quota: if granted { 1_048_576 } else { 0 },
        ..Default::default()
    })
}

/// The first of its steps: the FILES app's plugin (`ipfs`) is asked what
/// room the wallet has in the user's files, on the chain's tier.
fn icon_room_asked(out: Vec<Envelope>) -> Envelope {
    assert!(
        out.iter()
            .all(|e| e.method != "submit" && e.method != "app_write"),
        "the other plugin is asked first: {out:?}"
    );
    let usage = one(out, "app_usage");
    assert_eq!(usage.to, "ipfs", "{usage:?}");
    assert_eq!(
        usage.body,
        psio::to_pssz(&(ipfs_client_api::apps::tier::FILES,))
    );
    usage
}

/// The step where there is no room yet: the Files app is asked for it (it
/// asks the user in its own page), a megabyte on the same tier.
fn icon_room_requested(out: Vec<Envelope>) -> Envelope {
    assert!(
        out.iter()
            .all(|e| e.method != "submit" && e.method != "app_write"),
        "nothing is stored before there is room: {out:?}"
    );
    let request = one(out, "app_request");
    assert_eq!(request.to, "ipfs", "{request:?}");
    assert_eq!(
        request.body,
        psio::to_pssz(&(ipfs_client_api::apps::tier::FILES, 1_048_576u64))
    );
    request
}

/// Before the image is written, the file that is there now is read (the
/// icon before this one, put back if the token is not given the new one):
/// `icons/<token>` of the wallet's folder. Nothing is written or sent yet.
fn icon_before_read(out: Vec<Envelope>) -> Envelope {
    assert!(
        out.iter()
            .all(|e| e.method != "submit" && e.method != "app_write"),
        "what is there is read before it is replaced: {out:?}"
    );
    let read = one(out, "app_read");
    assert_eq!(read.to, "ipfs", "{read:?}");
    assert_eq!(read.body, psio::to_pssz(&("icons/7".to_string(),)));
    read
}

/// What the Files app answers a read: the file's bytes, or that none is there.
fn file(bytes: Option<&[u8]>) -> Vec<u8> {
    psio::to_pssz(&bytes.map(|b| b.to_vec()))
}

/// A write of `bytes` to the token's icon file, `icons/<token>` of the
/// wallet's folder of the user's files.
fn icon_file_written(out: Vec<Envelope>, bytes: &[u8]) -> Envelope {
    assert!(
        out.iter().all(|e| e.method != "submit"),
        "the image is stored before the token is given its handle: {out:?}"
    );
    let write = one(out, "app_write");
    assert_eq!(write.to, "ipfs", "{write:?}");
    let (path, written): (String, Vec<u8>) = psio::from_pssz(&write.body).unwrap();
    assert_eq!((path.as_str(), written.as_slice()), ("icons/7", bytes));
    write
}

/// The image is written into the wallet's folder of the user's files: one
/// file for the token, `icons/<token>`, these bytes.
fn icon_written(out: Vec<Envelope>) -> Envelope {
    icon_file_written(out, &ICON)
}

/// The token's icon file is taken out of the user's files.
fn icon_file_removed(out: Vec<Envelope>) -> Envelope {
    let remove = one(out, "app_remove");
    assert_eq!(remove.to, "ipfs", "{remove:?}");
    assert_eq!(remove.body, psio::to_pssz(&("icons/7".to_string(),)));
    remove
}

/// The last step: the wallet's own transaction of ONE action, the token
/// service's `setIcon(token, handle)`, the handle being the one the content
/// store gives these bytes. Returns the submit.
fn icon_submitted(out: Vec<Envelope>) -> Envelope {
    use psibase::ServiceWrapper;
    let submit = one(out, "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    let handle = psibase::package_handle(&ICON).to_bytes();
    assert_eq!(handle.len(), 36);
    assert_eq!(
        actions
            .into_iter()
            .map(|a| (a.method, a.data))
            .collect::<Vec<_>>(),
        [(
            method!("setIcon"),
            tokens::Wrapper::pack()
                .setIcon(OWN, handle)
                .rawData
                .to_vec()
        )]
    );
    submit
}

/// `set_icon` up to its transaction, where the wallet already has room
/// and `before` is the token's icon file now: asked, read, written, and
/// the submit returned.
fn icon_to_submit_over(request: u64, before: Option<&[u8]>) -> Envelope {
    let usage = icon_room_asked(set_icon(request));
    broker::reply(plugin, usage.request, OK, room(true));
    let out = sent();
    assert!(
        out.iter().all(|e| e.method != "app_request"),
        "room that is there is not asked for again: {out:?}"
    );
    let read = icon_before_read(out);
    broker::reply(plugin, read.request, OK, file(before));
    let write = icon_written(sent());
    broker::reply(plugin, write.request, OK, Vec::new());
    icon_submitted(sent())
}

/// The same where the token has no icon file yet.
fn icon_to_submit(request: u64) -> Envelope {
    icon_to_submit_over(request, None)
}

fn reply_to(out: &[Envelope], request: u64) -> (String, Vec<u8>) {
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(request))
        .unwrap_or_else(|| panic!("no reply to {request} in {out:?}"));
    (reply.method.clone(), reply.body.clone())
}

fn failure_of(out: &[Envelope], request: u64) -> String {
    let (method, body) = reply_to(out, request);
    assert_eq!(method, ERROR);
    psio::from_pssz::<String>(&body).unwrap()
}

fn applied_in(block: u32) -> Vec<u8> {
    psio::to_pssz(&host::Applied {
        id: Some([0xab; 32]),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: block,
            id: String::new(),
        }),
        answers: None,
    })
}

#[test]
fn a_send_within_the_true_balance_is_not_refused_by_a_form_whose_state_is_behind() {
    let subscription = start();
    // BEFORE THE FIRST ANSWER there is nothing to refuse on (the form
    // waits for the answer, as every read does).
    answer(subscription, 40);
    // The plugin has heard of 100.0000. Bob has since paid alice 150 (the
    // chain has it; the plugin has not heard: its stream is open and
    // silent). She sends 200: within what she truly has.
    let draft = api::Draft {
        account: "carol".into(),
        amount: "200".into(),
        ..api::Draft::of(api::draft::SEND)
    };
    // While live, at block 40, that is over what there is, and refused with its basis.
    assert_eq!(
        form_of(&draft).fields[1].problem,
        "You have 100.0000 as of block 40."
    );
    broker::advance(api::live::STALL_MS + 1);
    let live: api::Liveness = call("liveness", psio::to_pssz(&())).unwrap();
    assert_eq!(live.state, api::live::SILENT);
    let form = form_of(&draft);
    assert!(
        form.ready && form.fields.iter().all(|f| f.problem.is_empty()) && form.problem.is_empty(),
        "nothing is refused, and nothing is guessed: {form:?}"
    );
    assert!(
        !format!("{form:?}").contains("You have"),
        "no sentence is made of what was only heard: {form:?}"
    );
    // Placed: it goes to the chain, whose word is the truth.
    let out = place(41, &draft);
    let submit = one(out, "submit");
    assert_eq!(
        psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions[0]
            .method,
        method!("transfer")
    );
    broker::reply(plugin, submit.request, OK, applied_in(46));
    let (method, body) = reply_to(&sent(), 41);
    assert_eq!(method, OK);
    assert_eq!(
        psio::from_pssz::<api::Receipt>(&body)
            .unwrap()
            .text
            .as_deref(),
        Some("Sent 200.0000 psi to @carol: applied in block 46")
    );

    // News again, of a block BELOW the user's own last command (46): live,
    // and still behind its floor. Nothing is refused on it.
    block(subscription, 44, vec![]);
    let live: api::Liveness = call("liveness", psio::to_pssz(&())).unwrap();
    assert_eq!(live.state, api::live::LIVE);
    assert!(
        form_of(&draft).ready,
        "live but behind its own last command: {:?}",
        form_of(&draft)
    );
    // At the floor: what it holds has its basis again, and the sentence says it.
    block(subscription, 46, vec![]);
    assert_eq!(
        form_of(&draft).fields[1].problem,
        "You have 100.0000 as of block 46."
    );

    // A command the host applied WITHOUT naming a block: the tables must
    // have moved on from where they were before anything is refused on them.
    let small = api::Draft {
        amount: "1".into(),
        ..draft.clone()
    };
    let submit = one(place(42, &small), "submit");
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xcd; 32]),
            block: None,
            answers: None,
        }),
    );
    assert_eq!(reply_to(&sent(), 42).0, OK);
    assert!(form_of(&draft).ready);
    block(subscription, 47, vec![]);
    assert_eq!(
        form_of(&draft).fields[1].problem,
        "You have 100.0000 as of block 47."
    );

    // The stream ended and is being asked for again (a socket that
    // reconnects): not live, nothing refused; and place lets it through.
    broker::reply(
        plugin,
        subscription,
        ERROR,
        psio::to_pssz(&"lost: the connection dropped".to_string()),
    );
    sent();
    let form = form_of(&draft);
    assert!(form.ready, "{form:?}");
    assert!(place(43, &draft).iter().any(|e| e.method == "submit"));
}

#[test]
fn a_send_over_the_balance_is_refused_with_its_block_while_the_state_is_live() {
    let subscription = start();
    answer(subscription, 40);
    block(subscription, 57, vec![]);
    let draft = api::Draft {
        account: "bob".into(),
        amount: "100.0001".into(),
        ..api::Draft::of(api::draft::SEND)
    };
    let form = form_of(&draft);
    assert!(!form.ready);
    assert_eq!(form.fields[1].problem, "You have 100.0000 as of block 57.");
    // Refused before anything is signed, in the same words.
    let out = place(51, &draft);
    assert!(out.iter().all(|e| e.method != "submit"));
    assert_eq!(
        failure_of(&out, 51),
        "Amount: You have 100.0000 as of block 57."
    );
    // All of it is not over it.
    assert!(
        form_of(&api::Draft {
            amount: "100".into(),
            ..draft.clone()
        })
        .ready
    );
    // The other forms that spend the balance say the same.
    for kind in [
        api::draft::BURN,
        api::draft::PUT_IN,
        api::draft::NEW_ACCOUNT,
    ] {
        let form = form_of(&api::Draft {
            amount: "5000".into(),
            token: 1,
            name: "savings".into(),
            ..api::Draft::of(kind)
        });
        let amount = form.fields.iter().find(|f| f.name == "amount").unwrap();
        assert_eq!(
            amount.problem, "You have 100.0000 as of block 57.",
            "{kind}"
        );
    }
}

#[test]
fn an_outcome_that_is_not_applied_never_reaches_a_receipt_and_is_never_said_to_be_applied() {
    let subscription = start();
    answer(subscription, 40);
    let draft = api::Draft {
        account: "bob".into(),
        amount: "5".into(),
        ..api::Draft::of(api::draft::SEND)
    };
    let newest = || -> api::Request {
        call::<Connection<api::Request>>("requests", psio::to_pssz(&(Page::first(1),)))
            .unwrap()
            .edges[0]
            .node
            .clone()
    };

    // EVERY WAY `submit` COMES BACK THAT IS NOT `Applied`: the caller's
    // failure, a request that says so, and no receipt (so no "applied").
    const NOT_KNOWN: &str = "Sent 5.0000 psi to @bob; it is not known whether it was applied. Look at the token's activity before sending it again.";
    for (number, (answered, kind, said)) in [
        // Sent, and no word of what became of it (psicl: the push's connection failed).
        ("unknown-outcome: error sending request for url (http://node/push_transaction)", "unknown-outcome", NOT_KNOWN),
        // The page that was signing closed (the browser's host).
        ("unknown-outcome: the page that was signing this closed", "unknown-outcome", NOT_KNOWN),
        // The runtime's own timeout is the same kind.
        ("timed out", "unknown-outcome", NOT_KNOWN),
        // The chain refused it.
        ("chain: insufficient balance", "chain", "insufficient balance"),
        // Held by the node and never tried.
        ("host: the node did not try the transaction, so nothing was applied. The node's words: busy", "host", "the node did not try the transaction, so nothing was applied. The node's words: busy"),
        // The user said no.
        ("declined: you did not approve the transaction", "declined", "you did not approve the transaction"),
        ("key-replaced: this account's key was replaced; sign in again", "key-replaced", "this account's key was replaced; sign in again"),
        ("out-of-fuel: alice is out of fuel", "out-of-fuel", "alice is out of fuel"),
    ]
    .into_iter()
    .enumerate()
    {
        let request = 60 + number as u64;
        let submit = one(place(request, &draft), "submit");
        broker::reply(plugin, submit.request, ERROR, psio::to_pssz(&answered.to_string()));
        let out = sent();
        let failure = psibase_client_plugin::Error::new(failure_of(&out, request));
        assert_eq!((failure.kind(), failure.text()), (kind, said), "{answered}");
        assert!(!failure.text().contains("applied") || kind == "unknown-outcome" || kind == "host", "{answered}");
        assert!(!failure.message().contains(": applied"), "never the receipt's word: {answered}");
        let row = newest();
        assert_eq!((row.status.as_str(), row.kind.as_str(), row.error.as_str(), row.transaction.as_str()), (api::status::FAILED, kind, said, ""), "{answered}");
    }
    // The host's own reason for an unknown outcome is in the log, not lost.
    assert!(broker::logged()
        .iter()
        .any(|line| line.contains("the page that was signing this closed")));

    // The same through a command that asks another app's plugin first.
    // (Setting an icon: the Files app's plugin says the wallet has room
    // and stores the image; then the wallet's own one action is sent.)
    let submit = icon_to_submit(80);
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"unknown-outcome: the connection was lost".to_string()),
    );
    let out = sent();
    // (The token may have been given the image: it is left in the files.)
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    let failure = psibase_client_plugin::Error::new(failure_of(&out, 80));
    assert_eq!(failure.kind(), "unknown-outcome");
    assert_eq!(failure.text(), "Icon set for alice.cat (3 bytes); it is not known whether it was applied. Look at the token's activity before trying again.");

    // APPLIED, the only way to a receipt: with the block the node named, or with none.
    let submit = one(place(90, &draft), "submit");
    broker::reply(plugin, submit.request, OK, applied_in(44));
    let receipt: api::Receipt = psio::from_pssz(&reply_to(&sent(), 90).1).unwrap();
    assert_eq!(
        (receipt.text.as_deref(), receipt.block),
        (
            Some("Sent 5.0000 psi to @bob: applied in block 44"),
            Some(44)
        )
    );
    assert_eq!(newest().status, api::status::CONFIRMED);
    let submit = one(place(91, &draft), "submit");
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xab; 32]),
            block: None,
            answers: None,
        }),
    );
    let receipt: api::Receipt = psio::from_pssz(&reply_to(&sent(), 91).1).unwrap();
    assert_eq!(
        (receipt.text.as_deref(), receipt.block),
        (Some("Sent 5.0000 psi to @bob: applied"), None)
    );
}

#[test]
fn two_commands_in_flight_each_keep_their_own_words() {
    let subscription = start();
    answer(subscription, 40);
    // Three commands given before any is answered: a send, a command that
    // awaits another app's plugin before it submits, and a burn. Each one's
    // words were handed to it; there is nowhere they could be exchanged.
    let to_bob = api::Draft {
        account: "bob".into(),
        amount: "5".into(),
        ..api::Draft::of(api::draft::SEND)
    };
    let burn = api::Draft {
        amount: "1".into(),
        token: 1,
        ..api::Draft::of(api::draft::BURN)
    };
    let first = one(place(71, &to_bob), "submit");
    // (This one is still asking the Files app when the next is given.)
    let usage = icon_room_asked(set_icon(72));
    let third = one(place(73, &burn), "submit");
    broker::reply(plugin, usage.request, OK, room(true));
    let read = icon_before_read(sent());
    broker::reply(plugin, read.request, OK, file(None));
    let store = icon_written(sent());
    // Answered in the other order.
    broker::reply(plugin, third.request, OK, applied_in(43));
    let text = |out: &[Envelope], request| {
        psio::from_pssz::<api::Receipt>(&reply_to(out, request).1)
            .unwrap()
            .text
            .unwrap()
    };
    assert_eq!(text(&sent(), 73), "Burned 1.0000 psi: applied in block 43");
    broker::reply(plugin, store.request, OK, Vec::new());
    let second = icon_submitted(sent());
    broker::reply(plugin, first.request, OK, applied_in(41));
    assert_eq!(
        text(&sent(), 71),
        "Sent 5.0000 psi to @bob: applied in block 41"
    );
    broker::reply(plugin, second.request, OK, applied_in(42));
    assert_eq!(
        text(&sent(), 72),
        "Icon set for alice.cat (3 bytes): applied in block 42"
    );
}

/// WHERE SETTING AN ICON CAN END BEFORE IT IS DONE, and what the person
/// is told each time. What the wallet can know is refused before anything
/// is stored; then the image goes into the user's files (the Files app's
/// plugin, in a transaction of its own), then the token is given its
/// handle; and where that is not applied, the user's files are put back
/// as they were.
#[test]
fn setting_an_icon_stops_where_the_files_app_or_the_chain_refuses_and_says_which() {
    let subscription = start();
    answer(subscription, 40);
    let requests = || -> Vec<api::Request> {
        call::<Connection<api::Request>>("requests", psio::to_pssz(&(Page::first(10),)))
            .unwrap()
            .edges
            .into_iter()
            .map(|e| e.node)
            .collect()
    };
    let nothing_more = |out: &[Envelope]| {
        assert!(
            out.iter()
                .all(|e| !matches!(e.method.as_str(), "app_write" | "app_remove" | "submit")),
            "{out:?}"
        );
    };
    let icon_args = || psio::to_pssz(&(OWN, ICON.to_vec(), "image/png".to_string()));

    // What is no image is refused before anybody is asked.
    let out = about_own_token(
        60,
        "set_icon",
        psio::to_pssz(&(OWN, ICON.to_vec(), "text/html".to_string())),
        CAT,
    );
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    assert!(!failure_of(&out, 60).is_empty());

    // NOT THE TOKEN'S ISSUER: refused in the wallet's words, and the Files
    // app is asked nothing, so nothing is stored. (Token 1 is `psi`'s, and
    // alice holds it; token 7 with another issuer.)
    broker::request(
        plugin,
        VIEW,
        66,
        "set_icon",
        psio::to_pssz(&(1u32, ICON.to_vec(), "image/png".to_string())),
    );
    let out = sent();
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    nothing_more(&out);
    assert_eq!(
        failure_of(&out, 66),
        "Only a token's issuer sets its icon: psi is issued by @psi."
    );
    let bobs = CAT.replace(r#""issuer":"alice""#, r#""issuer":"bob""#);
    let out = about_own_token(67, "set_icon", icon_args(), &bobs);
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    nothing_more(&out);
    assert_eq!(
        failure_of(&out, 67),
        "Only a token's issuer sets its icon: bob.cat is issued by @bob."
    );

    // A CANCELLED TOKEN: the same, before anything is stored.
    let cancelled = CAT.replace(
        r#""name":"cat""#,
        r#""name":"cat","cancelled":"2026-12-17T00:00:00Z""#,
    );
    let out = about_own_token(68, "set_icon", icon_args(), &cancelled);
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    nothing_more(&out);
    assert_eq!(
        failure_of(&out, 68),
        "alice.cat is cancelled: its icon cannot be changed."
    );

    // NO ROOM YET, AND THE USER IS TO BE ASKED: the Files app asks in its
    // own page, and this call ends as that one did (`needs-user`); nothing
    // is stored and nothing is sent.
    let usage = icon_room_asked(set_icon(61));
    broker::reply(plugin, usage.request, OK, room(false));
    let asked = icon_room_requested(sent());
    broker::reply(
        plugin,
        asked.request,
        ERROR,
        psio::to_pssz(&"needs-user: /apps?grant=tokens".to_string()),
    );
    let out = sent();
    nothing_more(&out);
    let failure = psibase_client_plugin::Error::new(failure_of(&out, 61));
    assert_eq!(
        (failure.kind(), failure.text()),
        ("needs-user", "/apps?grant=tokens")
    );

    // THE USER REFUSED THE ROOM: the Files app's words, and nothing more.
    let usage = icon_room_asked(set_icon(62));
    broker::reply(plugin, usage.request, OK, room(false));
    let asked = icon_room_requested(sent());
    broker::reply(
        plugin,
        asked.request,
        ERROR,
        psio::to_pssz(&"declined: you did not let tokens keep files".to_string()),
    );
    let out = sent();
    nothing_more(&out);
    let failure = psibase_client_plugin::Error::new(failure_of(&out, 62));
    assert_eq!(
        (failure.kind(), failure.text()),
        ("declined", "you did not let tokens keep files")
    );

    // THE ROOM IS GIVEN, AND THE WRITE FAILS: the Files app's words; the
    // token service is sent nothing, and there is nothing to take out
    // again (a write that fails stores nothing).
    let usage = icon_room_asked(set_icon(63));
    broker::reply(plugin, usage.request, OK, room(false));
    let asked = icon_room_requested(sent());
    broker::reply(plugin, asked.request, OK, room(true));
    let read = icon_before_read(sent());
    broker::reply(plugin, read.request, OK, file(None));
    let write = icon_written(sent());
    broker::reply(
        plugin,
        write.request,
        ERROR,
        psio::to_pssz(&"chain: the quota of tokens is used up".to_string()),
    );
    let out = sent();
    nothing_more(&out);
    let failure = psibase_client_plugin::Error::new(failure_of(&out, 63));
    assert_eq!(
        (failure.kind(), failure.text()),
        ("chain", "the quota of tokens is used up")
    );
    // None of these was a command of the wallet's own yet: no request of
    // its own is listed for them.
    assert!(requests().is_empty(), "{:?}", requests());

    // THE IMAGE IS STORED AND THE TOKEN'S OWN TRANSACTION FAILS (out of
    // fuel, say): THE IMAGE IS TAKEN OUT OF THE USER'S FILES AGAIN, and
    // only then is the person told, in the chain's words as for any
    // command; the request is listed as failed.
    let submit = icon_to_submit(64);
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(
            &"chain: the icon's file is not in the file store: store it first".to_string(),
        ),
    );
    let out = sent();
    assert!(
        out.iter().all(|e| e.in_reply_to != Some(64)),
        "answered before the file was taken out: {out:?}"
    );
    let remove = icon_file_removed(out);
    broker::reply(plugin, remove.request, OK, Vec::new());
    let out = sent();
    nothing_more(&out);
    let failure = psibase_client_plugin::Error::new(failure_of(&out, 64));
    assert_eq!(
        (failure.kind(), failure.text()),
        (
            "chain",
            "the icon's file is not in the file store: store it first"
        )
    );
    let listed = requests();
    assert_eq!(
        (
            listed.len(),
            listed[0].status.as_str(),
            listed[0].error.as_str()
        ),
        (
            1,
            api::status::FAILED,
            "the icon's file is not in the file store: store it first"
        )
    );

    // THE SAME WHERE THE TOKEN HAD AN ICON FILE ALREADY: the file that was
    // there is written back in place of the new one (the token's icon is
    // still that file). And where the Files app cannot put it back, the
    // person is told why the command failed all the same, and the Files
    // app's reason is in the log.
    const BEFORE: [u8; 4] = [9, 8, 7, 6];
    let submit = icon_to_submit_over(69, Some(&BEFORE));
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"declined: you did not sign".to_string()),
    );
    let out = sent();
    assert!(out.iter().all(|e| e.method != "app_remove"), "{out:?}");
    let back = icon_file_written(out, &BEFORE);
    broker::reply(
        plugin,
        back.request,
        ERROR,
        psio::to_pssz(&"chain: the quota of tokens is used up".to_string()),
    );
    let failure = psibase_client_plugin::Error::new(failure_of(&sent(), 69));
    assert_eq!(
        (failure.kind(), failure.text()),
        ("declined", "you did not sign")
    );
    assert!(broker::logged().iter().any(|line| line.contains(
        "the icon file of token 7 could not be put back as it was: the quota of tokens is used up"
    )));

    // And where nothing refuses: applied, in the block the node named; the
    // image stays where it was written.
    let submit = icon_to_submit(65);
    broker::reply(plugin, submit.request, OK, applied_in(44));
    let out = sent();
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    let receipt: api::Receipt = psio::from_pssz(&reply_to(&out, 65).1).unwrap();
    assert_eq!(
        (receipt.text.as_deref(), receipt.block),
        (
            Some("Icon set for alice.cat (3 bytes): applied in block 44"),
            Some(44)
        )
    );
}

/// REMOVING AN ICON TAKES ITS IMAGE OUT OF THE USER'S FILES TOO, after
/// the token's own action was applied, and only the file the wallet keeps
/// for that token while it is still that image.
#[test]
fn removing_an_icon_takes_its_file_out_of_the_users_files_once_the_action_is_applied() {
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    // Token 7 has an icon: the handle the store gives `ICON`.
    let handle = psibase::package_handle(&ICON);
    let with_icon = CAT.replace(
        r#""icon":null"#,
        &format!(
            r#""icon":"{}""#,
            psibase::package_handle_text(&handle.to_bytes())
        ),
    );
    let remove = |request: u64| -> Envelope {
        let out = about_own_token(request, "remove_icon", psio::to_pssz(&(OWN,)), &with_icon);
        assert!(
            out.iter().all(|e| e.to != "ipfs"),
            "the files are not touched before the action is applied: {out:?}"
        );
        let submit = one(out, "submit");
        let actions = psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions;
        assert_eq!(
            actions
                .into_iter()
                .map(|a| (a.method, a.data))
                .collect::<Vec<_>>(),
            [(
                method!("removeIcon"),
                tokens::Wrapper::pack().removeIcon(OWN).rawData.to_vec()
            )]
        );
        submit
    };
    let read_asked = |out: Vec<Envelope>, request: u64| -> Envelope {
        assert!(
            out.iter().all(|e| e.in_reply_to != Some(request)),
            "answered before the file was looked at: {out:?}"
        );
        assert!(out.iter().all(|e| e.method != "app_remove"), "{out:?}");
        let read = one(out, "app_read");
        assert_eq!(read.to, "ipfs", "{read:?}");
        assert_eq!(read.body, psio::to_pssz(&("icons/7".to_string(),)));
        read
    };
    let receipt_of = |out: &[Envelope], request: u64| -> String {
        psio::from_pssz::<api::Receipt>(&reply_to(out, request).1)
            .unwrap()
            .text
            .unwrap()
    };

    // REFUSED BY THE CHAIN: the file stays; the Files app is asked nothing.
    let submit = remove(30);
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"chain: only the token's owner may do this".to_string()),
    );
    let out = sent();
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    assert_eq!(
        psibase_client_plugin::Error::new(failure_of(&out, 30)).text(),
        "only the token's owner may do this"
    );

    // APPLIED, AND THE FILE IS THE ICON'S IMAGE: read, then taken out, then
    // the receipt.
    let submit = remove(31);
    broker::reply(plugin, submit.request, OK, applied_in(50));
    let read = read_asked(sent(), 31);
    broker::reply(plugin, read.request, OK, file(Some(&ICON)));
    let out = sent();
    assert!(out.iter().all(|e| e.in_reply_to != Some(31)), "{out:?}");
    let removed = icon_file_removed(out);
    broker::reply(plugin, removed.request, OK, Vec::new());
    assert_eq!(
        receipt_of(&sent(), 31),
        "Icon removed from alice.cat: applied in block 50"
    );

    // APPLIED, AND ANOTHER FILE IS THERE (the icon was set from somewhere
    // else, or the person put another file there): it is left alone.
    let submit = remove(32);
    broker::reply(plugin, submit.request, OK, applied_in(51));
    let read = read_asked(sent(), 32);
    broker::reply(plugin, read.request, OK, file(Some(&[5, 5, 5])));
    let out = sent();
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    assert_eq!(
        receipt_of(&out, 32),
        "Icon removed from alice.cat: applied in block 51"
    );

    // APPLIED, AND NO FILE IS THERE: nothing to take out.
    let submit = remove(33);
    broker::reply(plugin, submit.request, OK, applied_in(52));
    let read = read_asked(sent(), 33);
    broker::reply(plugin, read.request, OK, file(None));
    let out = sent();
    assert!(out.iter().all(|e| e.to != "ipfs"), "{out:?}");
    assert_eq!(
        receipt_of(&out, 33),
        "Icon removed from alice.cat: applied in block 52"
    );

    // APPLIED, AND THE FILES APP CANNOT TAKE THE FILE OUT: the icon is
    // removed all the same (the receipt says so); the reason is logged.
    let submit = remove(34);
    broker::reply(plugin, submit.request, OK, applied_in(53));
    let read = read_asked(sent(), 34);
    broker::reply(plugin, read.request, OK, file(Some(&ICON)));
    let removed = icon_file_removed(sent());
    broker::reply(
        plugin,
        removed.request,
        ERROR,
        psio::to_pssz(&"chain: tokens may not keep files any more".to_string()),
    );
    assert_eq!(
        receipt_of(&sent(), 34),
        "Icon removed from alice.cat: applied in block 53"
    );
    assert!(broker::logged().iter().any(|line| line.contains(
        "the icon file of token 7 was not taken out of the user's files: tokens may not keep files any more"
    )));
}

/// What an issuer records for an account ahead of its accepting the
/// token: three commands, each the service's own action of that name.
#[test]
fn an_issuer_allows_denies_and_forgets_a_holder_each_by_its_own_action() {
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    let bob = psibase::AccountNumber::new(account("bob"));
    let pack = tokens::Wrapper::pack;
    let args = || psio::to_pssz(&(1u32, "bob".to_string()));
    for (request, method, action, said) in [
        (
            50,
            "allow_holder",
            pack().allowHolder(1, bob),
            "Approved: @bob may accept psi: applied in block 41",
        ),
        (
            51,
            "deny_holder",
            pack().denyHolder(1, bob),
            "Rejected: @bob may not accept psi: applied in block 41",
        ),
        (
            52,
            "forget_holder",
            pack().forgetHolder(1, bob),
            "Nothing is recorded for @bob and psi any more: applied in block 41",
        ),
    ] {
        broker::request(plugin, VIEW, request, method, args());
        let submit = one(sent(), "submit");
        let actions = psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions;
        assert_eq!(
            actions
                .into_iter()
                .map(|a| (a.method, a.data))
                .collect::<Vec<_>>(),
            // (The action's name and its packed arguments, as the SDK's
            // wrapper makes them: the three differ only in the name.)
            [(action.method, action.rawData.to_vec())],
            "{method}"
        );
        broker::reply(plugin, submit.request, OK, applied_in(41));
        let receipt: api::Receipt = psio::from_pssz(&reply_to(&sent(), request).1).unwrap();
        assert_eq!(receipt.text.as_deref(), Some(said), "{method}");
    }
    assert_eq!(
        [
            pack().allowHolder(1, bob).method,
            pack().denyHolder(1, bob).method,
            pack().forgetHolder(1, bob).method
        ],
        [
            method!("allowHolder"),
            method!("denyHolder"),
            method!("forgetHolder")
        ]
    );
    // Not an account: refused before anything is sent.
    assert!(submitted(
        53,
        "allow_holder",
        psio::to_pssz(&(1u32, "Not An Account".to_string()))
    )
    .is_err());
}

/// A right an issuer gives up is set by its BIT VALUE (`setTokenConf(token,
/// setting)`: 1, 2, 4), and is never taken back: turning one off is refused
/// in words before anything is sent.
#[test]
fn a_right_given_up_is_set_by_its_bit_and_turning_it_off_is_refused_before_anything_is_sent() {
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    let pack = tokens::Wrapper::pack;
    let flag = |request: u64, flag: &str, on: bool| {
        submitted(
            request,
            "set_flag",
            psio::to_pssz(&(1u32, flag.to_string(), on)),
        )
    };
    for (request, name, setting, bit) in [
        (
            50,
            api::flag::UNRECALLABLE,
            tokens::TokenSettings::UNRECALLABLE,
            1u8,
        ),
        (
            51,
            api::flag::UNFREEZABLE,
            tokens::TokenSettings::UNFREEZABLE,
            2,
        ),
        (
            52,
            api::flag::UNCANCELLABLE,
            tokens::TokenSettings::UNCANCELLABLE,
            4,
        ),
    ] {
        assert_eq!(setting, tokens::TokenSettings(bit), "{name}");
        assert_eq!(
            flag(request, name, true).unwrap(),
            [(
                method!("setTokenConf"),
                pack().setTokenConf(1, setting).rawData.to_vec()
            )],
            "{name}"
        );
        // Off: said, and nothing sent (`submitted` answers the refusal
        // only where there was no submit).
        assert_eq!(
            flag(request + 10, name, false).unwrap_err(),
            format!("{name} cannot be turned off again"),
        );
    }
    // Open to all is given up for good too.
    assert_eq!(
        flag(70, api::flag::OPEN_TO_ALL, false).unwrap_err(),
        "open-to-all cannot be turned off again"
    );
    // Who may hold it is the one that goes both ways.
    for (request, on) in [(71, true), (72, false)] {
        let sent = flag(request, api::flag::APPROVES_HOLDERS, on).unwrap();
        assert_eq!(
            sent,
            [(
                method!("setProxies"),
                pack()
                    .setProxies(
                        1,
                        if on {
                            tokens::Proxies::ACCEPT
                        } else {
                            tokens::Proxies::NONE
                        }
                    )
                    .rawData
                    .to_vec()
            )]
        );
    }
    // Not a flag.
    assert!(flag(73, "sees-all", true)
        .unwrap_err()
        .contains("a token's flag is"));
}

#[test]
fn the_wait_for_a_silence_is_one_sleep_for_news_that_came_and_never_arms_itself_without_news() {
    let subscription = start();
    // (EVERY sleep, of any length: the plugin has no other.)
    let sleeps = |out: &[Envelope]| -> Vec<Envelope> {
        out.iter()
            .filter(|e| e.to == HOST && e.method == "sleep")
            .cloned()
            .collect()
    };
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 40,
            answer: Some(SNAPSHOT.as_bytes().to_vec()),
            events: vec![],
            time: None,
        }),
    );
    let first = sleeps(&played::sent_where_every_name_is_registered(plugin));
    assert_eq!(first.len(), 1, "the first news starts the one wait");
    // News during the wait starts none beside it.
    broker::advance(1_000);
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 41,
            answer: None,
            events: vec![],
            time: None,
        }),
    );
    assert!(sleeps(&played::sent_where_every_name_is_registered(plugin)).is_empty());
    // The wait ends and news HAD come during it: one wait more, for that news.
    broker::advance(4_200);
    broker::reply(plugin, first[0].request, OK, Vec::new());
    let second = sleeps(&played::sent_where_every_name_is_registered(plugin));
    assert_eq!(second.len(), 1);
    // That wait ends and NOTHING came: silence is told once, and nothing waits any more.
    broker::advance(4_200);
    broker::reply(plugin, second[0].request, OK, Vec::new());
    let out = played::sent_where_every_name_is_registered(plugin);
    assert!(sleeps(&out).is_empty(), "no sleep without news: {out:?}");
    let (live,): (api::Liveness,) = psio::from_pssz(&one(out, "liveness_changed").body).unwrap();
    assert_eq!(live.state, api::live::SILENT);
    // However long the silence lasts, and whatever is asked meanwhile: no timer.
    broker::advance(60_000);
    broker::tick();
    let _: api::Liveness = call("liveness", psio::to_pssz(&())).unwrap();
    assert!(played::sent_where_every_name_is_registered(plugin)
        .iter()
        .all(|e| e.method != "sleep"));
    // A host whose sleep comes back EARLY (its clock did not move) does not make it spin either.
    broker::reply(
        plugin,
        subscription,
        NEXT,
        psio::to_pssz(&host::Update {
            block: 42,
            answer: None,
            events: vec![],
            time: None,
        }),
    );
    let third = sleeps(&played::sent_where_every_name_is_registered(plugin));
    assert_eq!(third.len(), 1, "the next news starts the one wait again");
    broker::reply(plugin, third[0].request, OK, Vec::new());
    assert!(
        played::sent_where_every_name_is_registered(plugin)
            .iter()
            .all(|e| e.method != "sleep"),
        "no news came: the wait is over, whatever the clock says"
    );
}

/// The actions of the one transaction a command of the wallet's view submits.
fn submitted(
    request: u64,
    method: &str,
    args: Vec<u8>,
) -> Result<Vec<(MethodNumber, Vec<u8>)>, String> {
    broker::request(plugin, VIEW, request, method, args);
    let out = sent();
    match out.iter().find(|e| e.method == "submit") {
        Some(submit) => Ok(psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions
            .into_iter()
            .map(|a| (a.method, a.data))
            .collect()),
        None => Err(psio::from_pssz::<String>(
            &out.iter()
                .find(|e| e.in_reply_to == Some(request))
                .expect("a reply")
                .body,
        )
        .unwrap()),
    }
}

#[test]
fn the_issuer_takes_and_freezes_and_a_trustee_sets_an_escrow_up_each_as_the_services_own_action() {
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    let n = |name: &str| psibase::AccountNumber::new(account(name));
    let chain = |trustee: &str, beneficiary: &str, kind: u8, tag: u64| tokens::Address {
        trustee: n(trustee),
        beneficiary: n(beneficiary),
        kind: tokens::Kind(kind),
        tag: tokens::Tag(tag),
    };
    let units = psibase::services::token_types::Quantity::new;
    let memo = |text: &str| psibase::Memo::try_from(text.to_string()).unwrap();
    let pack = tokens::Wrapper::pack;

    // What was "recall": the issuer's transfer out of an address, to the
    // token's retired address (which is the issuer's) or to its own balance.
    let bobs = api::Address::own("bob");
    let took = submitted(
        41,
        "take",
        psio::to_pssz(&(
            1u32,
            bobs.clone(),
            "5".to_string(),
            "oops".to_string(),
            true,
        )),
    )
    .unwrap();
    let retired = chain("alice", "alice", tokens_core::kind::RETIRED, 0);
    assert_eq!(
        took,
        [(
            method!("transfer"),
            pack()
                .transfer(
                    1,
                    chain("bob", "bob", 0, 0),
                    retired,
                    units(50000),
                    memo("oops"),
                    vec![],
                    tokens::TransferFlags::NONE,
                    tokens::Terms::NONE,
                )
                .rawData
                .to_vec()
        )]
    );
    let kept = submitted(
        42,
        "take",
        psio::to_pssz(&(
            1u32,
            api::Address::held("exchange", "bob", 16),
            "5".to_string(),
            String::new(),
            false,
        )),
    )
    .unwrap();
    assert_eq!(
        kept,
        [(
            method!("transfer"),
            pack()
                .transfer(
                    1,
                    chain("exchange", "bob", 16, 0),
                    own(),
                    units(50000),
                    memo(""),
                    vec![],
                    tokens::TransferFlags::NONE,
                    tokens::Terms::NONE,
                )
                .rawData
                .to_vec()
        )]
    );
    // The token's own addresses are not named as a source.
    assert!(submitted(
        43,
        "take",
        psio::to_pssz(&(
            1u32,
            api::Address::held("alice", "alice", tokens_core::kind::UNISSUED),
            "5".to_string(),
            String::new(),
            true
        ))
    )
    .is_err());

    let froze = submitted(44, "freeze", psio::to_pssz(&(1u32, bobs.clone(), true))).unwrap();
    assert_eq!(
        froze,
        [(
            method!("freeze"),
            pack()
                .freeze(1, chain("bob", "bob", 0, 0), true)
                .rawData
                .to_vec()
        )]
    );

    // A standing order of the user's own, placed and withdrawn.
    let at = api::Address::held("exchange", "alice", 16);
    let placed = submitted(45, "set_order", psio::to_pssz(&(1u32, at.clone(), true))).unwrap();
    assert_eq!(
        placed,
        [(
            method!("setOrder"),
            pack()
                .setOrder(1, chain("exchange", "alice", 16, 0), true, None)
                .rawData
                .to_vec()
        )]
    );

    // Setting an escrow up: the trustee is the user, the terms are the
    // service's bits, and with no standing order wanted it is withdrawn
    // again in the same transaction (which needs the row kept at zero).
    let tag = 0x4du64;
    let terms = api::EscrowTerms {
        trustee_withdraws: true,
        all_or_nothing: true,
        ..api::EscrowTerms::default()
    };
    let bits = tokens_core::terms::TRUSTEE_WITHDRAWS | tokens_core::terms::ALL_OR_NOTHING;
    let set_up = submitted(
        46,
        "set_up_escrow",
        psio::to_pssz(&(1u32, "carol".to_string(), 20u8, tag, terms.clone(), true)),
    )
    .unwrap();
    assert_eq!(
        set_up,
        [(
            method!("setOrder"),
            pack()
                .setOrder(
                    1,
                    chain("alice", "carol", 20, tag),
                    true,
                    Some(tokens::Terms(bits))
                )
                .rawData
                .to_vec()
        )]
    );
    let said = submitted(
        47,
        "set_up_escrow",
        psio::to_pssz(&(1u32, "carol".to_string(), 20u8, tag, terms.clone(), false)),
    )
    .unwrap_err();
    assert!(said.contains("kept at zero"), "{said}");
    let kept_terms = api::EscrowTerms {
        kept_at_zero: true,
        ..terms
    };
    let quiet = submitted(
        48,
        "set_up_escrow",
        psio::to_pssz(&(1u32, "carol".to_string(), 20u8, 0u64, kept_terms, false)),
    )
    .unwrap();
    assert_eq!(
        quiet.iter().map(|(method, _)| *method).collect::<Vec<_>>(),
        [method!("setOrder"), method!("setOrder")]
    );
    assert_eq!(
        quiet[1].1,
        pack()
            .setOrder(1, chain("alice", "carol", 20, 0), false, None)
            .rawData
            .to_vec()
    );
    // A kind below a trustee's own is refused before anything is sent.
    assert!(submitted(
        49,
        "set_up_escrow",
        psio::to_pssz(&(
            1u32,
            "carol".to_string(),
            1u8,
            0u64,
            api::EscrowTerms {
                trustee_withdraws: true,
                ..Default::default()
            },
            true
        ))
    )
    .is_err());

    // THE RULE between any two addresses, and a waiting transfer's
    // acceptance with what the receiver says.
    let moved = submitted(
        50,
        "transfer",
        psio::to_pssz(&(
            1u32,
            api::Address::held("alice", "carol", 20),
            api::Address::own("alice"),
            "1".to_string(),
            "back".to_string(),
        )),
    )
    .unwrap();
    assert_eq!(
        moved,
        [(
            method!("transfer"),
            pack()
                .transfer(
                    1,
                    chain("alice", "carol", 20, 0),
                    own(),
                    units(10000),
                    memo("back"),
                    vec![],
                    tokens::TransferFlags::NONE,
                    tokens::Terms::NONE,
                )
                .rawData
                .to_vec()
        )]
    );
}

// ---------------------------------------------------------------------
// One token's balances in three groups, and the three figures of the list
// (gofractally/psibase#2404): what the plugin reads for them. The
// grouping and every kind of row are tests/groups.rs.

#[test]
fn the_list_of_tokens_is_said_from_the_tables_and_fuel_as_the_view_was_told() {
    let subscription = start();
    answer(subscription, 40);
    // Nothing is asked of the node: the rows are what the tables hold.
    let none: Option<api::FuelSaid> = None;
    let page: Connection<api::TokenFigures> =
        call("figures", psio::to_pssz(&(none, Page::first(10)))).unwrap();
    assert_eq!(page.edges.len(), 1);
    let psi = &page.edges[0].node;
    assert_eq!(
        (psi.token_name.as_str(), psi.route.as_str()),
        ("psi", "/token/1")
    );
    assert_eq!(
        psi.figures
            .iter()
            .map(|f| (f.label.as_str(), f.figure.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Yours", "100.0000"),
            ("Held for you", "0.0000"),
            ("Held by you", "0.0000")
        ]
    );
    // The billing service's word, as a view was told it, is held for the user.
    let said = Some(api::FuelSaid {
        token: 1,
        credit: "2.0000".into(),
        waiting: "0.5000".into(),
    });
    let page: Connection<api::TokenFigures> =
        call("figures", psio::to_pssz(&(said, Page::first(10)))).unwrap();
    assert_eq!(page.edges[0].node.figures[1].figure, "2.5000");
    assert!(sent()
        .iter()
        .all(|e| e.method != "query" && e.method != "read"));
    // Another app's plugin is told none of it.
    broker::request(
        plugin,
        "shop",
        950,
        "figures",
        psio::to_pssz(&(Option::<api::FuelSaid>::None, Page::first(10))),
    );
    assert_eq!(
        sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(950))
            .unwrap()
            .method,
        ERROR
    );
}

/// WHAT THE NETWORK SAID OF WHO BILLS, as a played answer has it: the
/// field with an account, the field null (nobody bills), or no field.
#[derive(Clone, Copy, Debug)]
enum Bills {
    Named(&'static str),
    Nobody,
    NotSaid,
}

impl Bills {
    /// The field, with the comma before it; nothing where it is left out.
    fn field(self) -> String {
        match self {
            Bills::Named(account) => format!(r#","billingService":"{account}""#),
            Bills::Nobody => r#","billingService":null"#.to_string(),
            Bills::NotSaid => String::new(),
        }
    }
    /// The account whose escrow of the fuel kind is the fuel, if any is.
    fn account(self) -> Option<&'static str> {
        match self {
            Bills::Named(account) => Some(account),
            Bills::Nobody | Bills::NotSaid => None,
        }
    }
}

/// THE ROWS OF THE TABLES ARE WORDED BY THE ACCOUNT THE WALLET'S OWN
/// ANSWER NAMES AS BILLING (the field `billingService` of the answer the
/// tables were filled from): what THAT account holds for the user under
/// the fuel kind is the fuel, in the list of accounts and in the figures
/// of the list of tokens. Alice has two escrows of that kind, one with
/// `fuel` and one with the base's `vserver`: which is the fuel follows
/// the answer, and neither is where the network names nobody or the
/// answer does not say. The fault this catches: an account written into
/// the wallet again, and an answer's word not carried to the rows.
#[test]
fn the_tables_fuel_is_what_the_account_the_wallets_own_answer_names_holds() {
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    for bills in [
        Bills::Named("fuel"),
        Bills::Named("vserver"),
        Bills::Nobody,
        Bills::NotSaid,
    ] {
        std::thread::scope(|scope| {
            let run = scope.spawn(move || {
                let token = r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;
                let row = |trustee: &str, kind: u8, amount: u64, terms: u8| {
                    format!(
                        r#"{{"node":{{"tokenId":1,"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"0","amount":"{amount}","terms":{terms},"orders":0,{token}}}}}"#
                    )
                };
                let snapshot = format!(
                    r#"{{"data":{{"mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]{}}}}}"#,
                    row("alice", 0, 1_000_000, 3),
                    row("fuel", kind, 4_500, 5),
                    row("vserver", kind, 3_000, 5),
                    bills.field(),
                );
                let subscription = start();
                answer_with(subscription, 40, &snapshot);
                let rows: Connection<api::AccountRow> =
                    call("accounts", psio::to_pssz(&(0u32, Page::first(10)))).unwrap();
                let mut said: Vec<(&str, &str)> = rows
                    .edges
                    .iter()
                    .filter(|e| !e.node.keeper.is_empty())
                    .map(|e| (e.node.keeper.as_str(), e.node.shown.detail.as_str()))
                    .collect();
                // (By the keeper's name: the list's own order is its keys'.)
                said.sort();
                let other = format!("account type {kind}");
                let word = |keeper: &str| match bills.account() == Some(keeper) {
                    true => "fuel",
                    false => other.as_str(),
                };
                assert_eq!(
                    said,
                    [("fuel", word("fuel")), ("vserver", word("vserver"))],
                    "{bills:?}"
                );
                // The figures: the credit a view was told of counts with
                // the named account's escrow (2.0000 and what waits in
                // that escrow), beside the other escrow; and where nobody
                // is named it counts nowhere.
                let told = Some(api::FuelSaid {
                    token: 1,
                    credit: "2.0000".into(),
                    waiting: "0.0000".into(),
                });
                let page: Connection<api::TokenFigures> =
                    call("figures", psio::to_pssz(&(told, Page::first(10)))).unwrap();
                let held = match bills.account() {
                    Some(_) => "2.7500",
                    None => "0.7500",
                };
                assert_eq!(page.edges[0].node.figures[1].figure, held, "{bills:?}");
            });
            if let Err(panic) = run.join() {
                std::panic::resume_unwind(panic);
            }
        });
    }
}

/// A TOKEN'S GROUPS ARE WORDED BY THE ACCOUNT THEIR OWN ANSWER NAMES AS
/// BILLING: the page of the token's rows is read of the node, and who
/// bills is asked in that same query and taken from that same answer,
/// not from what the wallet's tables were filled with (this wallet's
/// tables were told `fuel`; the page is told what each case says). The
/// fault this catches: the page's fuel worded by an account written into
/// the wallet, or by an older answer than the rows'.
#[test]
fn a_tokens_fuel_is_what_the_account_its_own_answer_names_holds() {
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    let subscription = start();
    answer(subscription, 40);
    let holding = format!("Holding · type {kind}");
    for (request, bills) in [
        (931, Bills::Named("fuel")),
        (932, Bills::Named("vserver")),
        (933, Bills::Nobody),
        (934, Bills::NotSaid),
    ] {
        let none: Option<api::FuelSaid> = None;
        broker::request(
            plugin,
            VIEW,
            request,
            "groups",
            psio::to_pssz(&(1u32, none, 0u32)),
        );
        let asked = one(sent(), "query");
        let text = query_of(&asked);
        assert!(
            text.contains("billingService") && !text.contains("vserver") && !text.contains("fuel"),
            "the page asks who bills, and names no account: {text}"
        );
        let row = |trustee: &str, kind: u8, amount: u64, terms: u8| {
            format!(
                r#"{{"node":{{"tokenId":1,"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"0","amount":"{amount}","terms":{terms},"orders":0}}}}"#
            )
        };
        let rows = format!(
            r#"{{"data":{{"mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}}{},"headBlock":77}}}}"#,
            row("alice", 0, 1_000_000, 3),
            row("fuel", kind, 4_500, 5),
            row("vserver", kind, 3_000, 5),
            bills.field(),
        );
        broker::reply(plugin, asked.request, OK, psio::to_pssz(&rows.into_bytes()));
        let reply = sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(request))
            .expect("the groups");
        assert_eq!(
            reply.method,
            OK,
            "{:?}",
            psio::from_pssz::<String>(&reply.body)
        );
        let g: api::Groups = psio::from_pssz(&reply.body).unwrap();
        let name = |keeper: &str| match bills.account() == Some(keeper) {
            true => "Fuel",
            false => holding.as_str(),
        };
        assert_eq!(
            g.held_for_you
                .rows
                .iter()
                .map(|r| (r.party.as_str(), r.name.as_str()))
                .collect::<Vec<_>>(),
            [("fuel", name("fuel")), ("vserver", name("vserver"))],
            "{bills:?}"
        );
    }
}

#[test]
fn a_tokens_groups_are_read_from_both_of_its_lists_at_a_block() {
    let subscription = start();
    answer(subscription, 40);
    let none: Option<api::FuelSaid> = None;
    broker::request(
        plugin,
        VIEW,
        905,
        "groups",
        psio::to_pssz(&(1u32, none, 0u32)),
    );
    // ONE query for a page of each of the two lists within the token.
    let asked = one(sent(), "query");
    let text = query_of(&asked);
    assert!(
        text.contains(r#"mine(user: "alice", tokenId: 1, first: 100)"#)
            && text.contains(r#"heldByMe(user: "alice", tokenId: 1, first: 100)"#)
            && text.contains("headBlock"),
        "{text}"
    );
    let row = |trustee: &str, beneficiary: &str, kind: u8, tag: u64, amount: u64, terms: u8| {
        format!(
            r#"{{"node":{{"tokenId":1,"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"{tag}","amount":"{amount}","terms":{terms},"orders":0}}}}"#
        )
    };
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":true}}}},"headBlock":77}}}}"#,
        row("alice", "alice", 0, 0, 1_000_000, 3),
        row("bob", "alice", 1, 0xa7, 50_000, 0x43),
        row("exchange", "alice", 16, 0, 125_000, 0x23),
        row("alice", "carol", 16, 0, 20_000, 0x01),
    );
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&rows.into_bytes()));
    // What the sender of the payment that waits wrote is asked by the
    // number of its transfer (the row's tag); where that cannot be read
    // the row is still shown.
    let asked = one(sent(), "query");
    assert!(
        query_of(&asked).contains(r#"transfers(user: "alice", seqs: ["167"])"#),
        "{}",
        query_of(&asked)
    );
    broker::reply(
        plugin,
        asked.request,
        ERROR,
        psio::to_pssz(&"refused: not now".to_string()),
    );
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "query" && e.method != "read"),
        "accepted (the own row is there): nothing more is asked"
    );
    let reply = out
        .into_iter()
        .find(|e| e.in_reply_to == Some(905))
        .expect("the groups");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    let g: api::Groups = psio::from_pssz(&reply.body).unwrap();
    assert_eq!((g.title.as_str(), g.block, g.accepted), ("psi", 77, true));
    assert_eq!(
        (
            g.yours.total.as_str(),
            g.held_for_you.total.as_str(),
            g.held_by_you.total.as_str()
        ),
        ("100.0000", "17.5000", "2.0000")
    );
    assert_eq!(
        g.held_for_you
            .rows
            .iter()
            .map(|r| (r.party.as_str(), r.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("bob", "Payment · waiting"),
            ("exchange", "Holding · type 16")
        ]
    );
    assert_eq!(g.held_for_you.rows[0].actions[0].label, "Claim");
    assert_eq!(g.held_by_you.rows[0].actions[0].label, "Take back");
    // The list of what she holds for others goes on: said, and no total claimed.
    assert_eq!(
        (
            g.more.as_str(),
            g.held_by_you.total_note.as_str(),
            g.held_for_you.total_note.as_str()
        ),
        (
            "There are more than were read: the totals are of these rows.",
            "and more",
            ""
        )
    );

    // A row's action is placed by its draft: taking back what she holds
    // for carol is the service's one transfer, to her own balance.
    let take = g.held_by_you.rows[0].actions[0].draft.clone();
    broker::request(
        plugin,
        VIEW,
        906,
        "place",
        psio::to_pssz(&(api::Draft {
            amount: "1.5".into(),
            memo: "done".into(),
            ..take
        },)),
    );
    let submit = one(sent(), "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!(
        actions.iter().map(|a| a.method).collect::<Vec<_>>(),
        [method!("transfer")]
    );
    assert_eq!(
        actions[0].data,
        transfer(
            tokens::Address {
                trustee: psibase::AccountNumber::new(account("alice")),
                beneficiary: psibase::AccountNumber::new(account("carol")),
                kind: tokens::Kind(16),
                tag: tokens::Tag::NONE,
            },
            own(),
            15_000,
            "done"
        )
    );
}

// ---------------------------------------------------------------------
// Accept all (gofractally/psibase#2549)

/// Alice's wallet with two tokens she has accepted (psi: 1, four places;
/// cat: 7, two places).
const TWO_TOKENS: &str = r#"{"data":{
  "mine":{"edges":[
    {"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
      "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}},
    {"node":{"tokenId":7,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"500","terms":3,"orders":0,
      "token":{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"1000","retired":"0","maxIssued":"100000","icon":null,"name":"cat"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// The wallet above, answered at block 40.
fn with_two_tokens() -> u64 {
    let subscription = start();
    let update = host::Update {
        block: 40,
        answer: Some(TWO_TOKENS.as_bytes().to_vec()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent();
    subscription
}

/// `from` sent `to` this much of `token`, and it waits (`tag`).
fn waits(token: u32, from: &str, to: &str, tag: u64, amount: u64) -> Event {
    let (from, to) = (account(from), account(to));
    Event::Transferred {
        token,
        seq: tag,
        from: Addr::own(from),
        from_terms: 0,
        to: Addr::tagged(from, to, tokens_core::kind::WAITING, tag),
        to_terms: tokens_core::terms::WAITING,
        amount,
        flags: 0,
        memo: "for you".into(),
        data: vec![],
        by: from,
    }
}

/// The waiting transfer `tag` that `from` sent `to` went into `into`'s own
/// balance: accepted by its receiver, or taken back by its sender.
fn settled(token: u32, from: &str, to: &str, tag: u64, amount: u64, into: &str) -> Event {
    let (from, to, into) = (account(from), account(to), account(into));
    Event::Transferred {
        token,
        seq: tag + 1,
        from: Addr::tagged(from, to, tokens_core::kind::WAITING, tag),
        from_terms: tokens_core::terms::WAITING,
        to: Addr::own(into),
        to_terms: 0,
        amount,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: into,
    }
}

/// The transfer that accepts the waiting transfer `tag` from `from`, as
/// the service's own wrapper packs it.
fn accepting(token: u32, from: &str, tag: u64, units: u64) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let me = psibase::AccountNumber::new(account("alice"));
    tokens::Wrapper::pack()
        .transfer(
            token,
            tokens::Address {
                trustee: psibase::AccountNumber::new(account(from)),
                beneficiary: me,
                kind: tokens::Kind::WAITING,
                tag: tokens::Tag(tag),
            },
            tokens::Address::own(me),
            psibase::services::token_types::Quantity::new(units),
            psibase::Memo::try_from(String::new()).unwrap(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .rawData
        .to_vec()
}

/// What the plugin lists as waiting: (token, sender, tag's last two hex digits, settling).
fn waiting_now() -> Vec<(u32, String, String, bool)> {
    let list: Connection<api::PendingTransfer> =
        call("waiting", psio::to_pssz(&(Page::first(100),))).unwrap();
    list.edges
        .into_iter()
        .map(|e| e.node)
        .filter(|w| w.incoming)
        .map(|w| {
            (
                w.token_id,
                w.creditor,
                format!("{:02x}", w.tag),
                w.settling == Some(true),
            )
        })
        .collect()
}

/// `accept_all(token)` as a view gives it: what the plugin sent, and the
/// transaction's actions (method, packed arguments) with its request at
/// the host; `None` where no transaction was made.
fn accept_all(
    request: u64,
    token: u32,
) -> (Vec<Envelope>, Option<(u64, Vec<(MethodNumber, Vec<u8>)>)>) {
    broker::request(
        plugin,
        VIEW,
        request,
        "accept_all",
        psio::to_pssz(&(token,)),
    );
    let out = sent();
    let submit = out.iter().find(|e| e.method == "submit").map(|submit| {
        let actions = psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions;
        (
            submit.request,
            actions.into_iter().map(|a| (a.method, a.data)).collect(),
        )
    });
    (out, submit)
}

fn applied(submit: u64) -> Vec<Envelope> {
    broker::reply(
        plugin,
        submit,
        OK,
        psio::to_pssz(&host::Applied {
            id: Some([0xab; 32]),
            block: None,
            answers: None,
        }),
    );
    sent()
}

/// Three transfers wait for alice from two senders in two tokens she has
/// accepted; a fourth is of a token she has not; and one she sent waits
/// for bob.
fn three_wait(subscription: u64) {
    let out = block(
        subscription,
        41,
        vec![
            waits(1, "bob", "alice", 0xa1, 25_000),
            waits(1, "carol", "alice", 0xa2, 10_000),
            waits(7, "bob", "alice", 0xa3, 300),
            waits(9, "dave", "alice", 0xa4, 5),
            waits(1, "alice", "bob", 0xa5, 7),
        ],
    );
    // (Token 9 is new to the wallet: its details are asked for, once.)
    for asked in out.iter().filter(|e| e.method == "query") {
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(
                &r#"{"data":{"tokens":[{"id":9,"precision":0,"flags":0,"issuer":"dave","issued":"1000","retired":"0","maxIssued":"100000","icon":null,"name":"dog"}]}}"#
                    .to_string()
                    .into_bytes(),
            ),
        );
    }
    sent();
}

// FAULT: one transaction a row; an accept in another order than the list;
// a row of a token not accepted, a row the user sent, taken too; a read of
// the node to learn what waits.
#[test]
fn accept_all_is_one_transaction_of_one_transfer_a_waiting_row_in_the_lists_order() {
    let subscription = with_two_tokens();
    three_wait(subscription);
    // (The list's order: the token, then the SPELLINGS of the two
    // accounts. Not the order of the table's key, which holds their
    // numbers: carol's number is under bob's.)
    assert_eq!(
        waiting_now(),
        [
            (1, "bob".to_string(), "a1".to_string(), false),
            (1, "carol".to_string(), "a2".to_string(), false),
            (7, "bob".to_string(), "a3".to_string(), false),
            (9, "dave".to_string(), "a4".to_string(), false),
        ]
    );
    // The approval is the plugin's form: the count, and the total of each token.
    let form: api::Form = call(
        "form",
        psio::to_pssz(&(api::Draft::of(api::draft::ACCEPT_ALL),)),
    )
    .unwrap();
    assert_eq!(
        (form.title.as_str(), form.ready, form.problem.as_str()),
        ("Accept 3 transfers: 3.5000 psi, 3.00 alice.cat", true, "")
    );
    assert_eq!(form.caution, "");

    let (out, submit) = accept_all(61, 0);
    assert!(
        out.iter()
            .all(|e| !matches!(e.method.as_str(), "query" | "read_at" | "sleep")),
        "the node was asked: {out:?}"
    );
    assert_eq!(out.iter().filter(|e| e.method == "submit").count(), 1);
    let (submit, actions) = submit.unwrap();
    assert_eq!(
        actions,
        [
            (method!("transfer"), accepting(1, "bob", 0xa1, 25_000)),
            (method!("transfer"), accepting(1, "carol", 0xa2, 10_000)),
            (method!("transfer"), accepting(7, "bob", 0xa3, 300)),
        ]
    );
    // THE PLUGIN'S PENDING STATE: the three are settling, and the views
    // were told to read the list again; the fourth is as it was.
    assert!(events_of(&out).contains(&"escrow_changed"), "{out:?}");
    assert_eq!(
        waiting_now()
            .into_iter()
            .map(|w| (w.2, w.3))
            .collect::<Vec<_>>(),
        [
            ("a1".to_string(), true),
            ("a2".to_string(), true),
            ("a3".to_string(), true),
            ("a4".to_string(), false),
        ]
    );
    let out = applied(submit);
    let reply = out.iter().find(|e| e.in_reply_to == Some(61)).unwrap();
    assert_eq!(reply.method, OK);
    let receipt: api::Receipt = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        receipt.text.as_deref(),
        Some("Accepted 3 transfers: 3.5000 psi, 3.00 alice.cat: applied")
    );
    let requests: Connection<api::Request> =
        call("requests", psio::to_pssz(&(Page::first(1),))).unwrap();
    assert_eq!(
        requests.edges[0].node.what,
        "accept 3 transfers: 3.5000 psi, 3.00 alice.cat"
    );
    // Applied, and its events not heard yet: still settling, not offered again.
    assert!(waiting_now().iter().take(3).all(|w| w.3));
    // The transaction's events take the rows away; nothing is asked of the node.
    let out = block(
        subscription,
        42,
        vec![
            settled(1, "bob", "alice", 0xa1, 25_000, "alice"),
            settled(1, "carol", "alice", 0xa2, 10_000, "alice"),
            settled(7, "bob", "alice", 0xa3, 300, "alice"),
        ],
    );
    assert!(
        out.iter()
            .all(|e| !matches!(e.method.as_str(), "query" | "read_at")),
        "{out:?}"
    );
    assert_eq!(
        waiting_now(),
        [(9, "dave".to_string(), "a4".to_string(), false)]
    );
}

// FAULT: the rows a view drew are sent, though one has left the picture
// since (its sender took it back): the whole transaction would fail.
#[test]
fn accept_all_leaves_out_a_row_that_is_no_longer_in_the_picture() {
    let subscription = with_two_tokens();
    three_wait(subscription);
    // Bob takes back what he sent of psi.
    block(
        subscription,
        42,
        vec![settled(1, "bob", "alice", 0xa1, 25_000, "bob")],
    );
    let form: api::Form = call(
        "form",
        psio::to_pssz(&(api::Draft::of(api::draft::ACCEPT_ALL),)),
    )
    .unwrap();
    assert_eq!(form.title, "Accept 2 transfers: 1.0000 psi, 3.00 alice.cat");
    let (_, submit) = accept_all(62, 0);
    assert_eq!(
        submit.unwrap().1,
        [
            (method!("transfer"), accepting(1, "carol", 0xa2, 10_000)),
            (method!("transfer"), accepting(7, "bob", 0xa3, 300)),
        ]
    );
}

// FAULT: rows left marked as being accepted after a transaction that was
// not applied (nothing is offered on them any more); a failure said as done.
#[test]
fn accept_all_that_the_chain_refuses_accepts_nothing_and_leaves_the_list_as_it_was() {
    let subscription = with_two_tokens();
    three_wait(subscription);
    let before = waiting_now();
    let (_, submit) = accept_all(63, 0);
    broker::reply(
        plugin,
        submit.unwrap().0,
        ERROR,
        psio::to_pssz(&"no such balance: it was taken back".to_string()),
    );
    let out = sent();
    let reply = out.iter().find(|e| e.in_reply_to == Some(63)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(
        psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .contains("no such balance: it was taken back"),
        "the chain's own words"
    );
    assert!(events_of(&out).contains(&"escrow_changed"), "{out:?}");
    assert_eq!(waiting_now(), before, "every row is there, none settling");
}

// FAULT: no bound (a transaction of more actions than the host takes); a
// bound that takes other rows than the first of the list; words that say
// all where some stay.
#[test]
fn accept_all_takes_the_first_sixteen_and_says_how_many_wait() {
    let subscription = with_two_tokens();
    block(
        subscription,
        41,
        (0..18u64)
            .map(|i| waits(1, "bob", "alice", 0x100 + i, 10_000))
            .collect(),
    );
    let form: api::Form = call(
        "form",
        psio::to_pssz(&(api::Draft::of(api::draft::ACCEPT_ALL),)),
    )
    .unwrap();
    assert_eq!(
        form.title,
        "Accept the first 16 of 18 transfers: 16.0000 psi"
    );
    assert!(
        form.caution.starts_with("2 more stay listed"),
        "{}",
        form.caution
    );
    let (_, submit) = accept_all(64, 0);
    let (submit, actions) = submit.unwrap();
    assert_eq!(api::ACCEPT_ALL_MOST, 16);
    assert_eq!(
        actions,
        (0..16u64)
            .map(|i| (method!("transfer"), accepting(1, "bob", 0x100 + i, 10_000)))
            .collect::<Vec<_>>()
    );
    applied(submit);
    let settling = waiting_now().iter().filter(|w| w.3).count();
    assert_eq!((settling, waiting_now().len()), (16, 18));
}

// FAULT: one token's button accepts every token's rows; an empty
// transaction is sent where nothing can be accepted.
#[test]
fn accept_all_of_one_token_takes_that_tokens_rows_and_is_refused_where_none_can_be_taken() {
    let subscription = with_two_tokens();
    three_wait(subscription);
    let (_, submit) = accept_all(65, 7);
    assert_eq!(
        submit.unwrap().1,
        [(method!("transfer"), accepting(7, "bob", 0xa3, 300))]
    );
    // Token 9 is not accepted: its payment is accepted with its terms, by itself.
    let (out, submit) = accept_all(66, 9);
    assert!(submit.is_none());
    let reply = out.iter().find(|e| e.in_reply_to == Some(66)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body)
        .unwrap()
        .contains("Nothing that waits for you can be accepted here now."));
    let form: api::Form = call(
        "form",
        psio::to_pssz(&(api::Draft {
            token: 9,
            ..api::Draft::of(api::draft::ACCEPT_ALL)
        },)),
    )
    .unwrap();
    assert!(!form.ready);
}

// FAULT: a transfer its token's issuer has frozen is put in the
// transaction (the chain refuses it, and with it every other); a row
// whose amount cannot be read is sent as nothing.
#[test]
fn accept_all_takes_no_frozen_row_and_none_it_cannot_read() {
    use tokens_client_plugin::ticket::{self, Waits};
    let psi = api::TokenInfo {
        id: 1,
        precision: 4,
        label: "psi".into(),
        ..Default::default()
    };
    let row = |tag: u64, amount: &'static str, frozen: bool| Waits {
        token: 1,
        creditor: "bob",
        debitor: "alice",
        tag,
        amount,
        frozen,
    };
    let taken = ticket::claimable(
        [
            row(0xa1, "1.0000", false),
            row(0xa2, "2.0000", true),
            row(0xa3, "not a number", false),
            row(0xa4, "0.5000", false),
        ],
        "alice",
        0,
        |_| Some(psi.clone()),
    );
    assert_eq!(
        taken.rows.iter().map(|r| r.2).collect::<Vec<_>>(),
        [0xa1, 0xa4]
    );
    assert_eq!((taken.eligible, taken.sums.len()), (2, 1));
    assert_eq!(
        ticket::claimable_words(&taken),
        format!("2 transfers: {}", taken.sums[0])
    );
    assert!(taken.sums[0].starts_with("1.5000"), "{}", taken.sums[0]);
}

// ---------------------------------------------------------------------
// A token's name: what an issuer may call one, and what may be typed for
// a token.
// ---------------------------------------------------------------------

/// A call of the wallet's view that is not answered at once: the query it
/// asks the node (`Ok`), or the words it is refused in (`Err`).
fn asks_node(request: u64, method: &str, args: Vec<u8>) -> Result<Envelope, String> {
    broker::request(plugin, VIEW, request, method, args);
    let out = sent();
    if let Some(reply) = out.iter().find(|e| e.in_reply_to == Some(request)) {
        assert_eq!(reply.method, ERROR, "{method}: answered without the node");
        assert!(
            out.iter()
                .all(|e| e.method != "query" && e.method != "submit"),
            "{method}: a refusal asks and sends nothing"
        );
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(one(out, "query"))
}

/// The reply to `request`, after the node answered `asked` with `json`.
fn answered<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    request: u64,
    asked: &Envelope,
    json: &str,
) -> T {
    broker::reply(
        plugin,
        asked.request,
        OK,
        psio::to_pssz(&json.as_bytes().to_vec()),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(request))
        .expect("a reply");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    psio::from_pssz(&reply.body).unwrap()
}

/// A token as the node answers it: `name` is its text, or `null`.
fn token_json(id: u32, issuer: &str, name: &str) -> String {
    format!(
        r#"{{"id":{id},"precision":2,"flags":0,"issuer":"{issuer}","issued":"0","retired":"0","maxIssued":"100000","icon":null,"name":{name}}}"#
    )
}

#[test]
fn what_is_typed_for_a_token_is_its_label_or_its_number_and_one_word_is_the_token_of_that_account()
{
    let subscription = start();
    answer(subscription, 40);
    let find = |request: u64, text: &str| {
        asks_node(request, "find_token", psio::to_pssz(&(text.to_string(),)))
    };

    // ONE WORD is the token of that name issued by the account of that
    // name; capitals are read as small letters.
    for (request, typed) in [(700, "psi"), (701, "PSI"), (702, " Psi ")] {
        let asked = find(request, typed).unwrap();
        assert!(
            query_of(&asked).contains(r#"tokenByName(issuer: "psi", name: "psi")"#),
            "{typed}: {}",
            query_of(&asked)
        );
        let found: Option<api::TokenInfo> = answered(
            request,
            &asked,
            &format!(
                r#"{{"data":{{"tokenByName":{}}}}}"#,
                token_json(1, "psi", r#""psi""#)
            ),
        );
        let found = found.expect(typed);
        // The network's token is called by its name alone.
        assert_eq!(
            (
                found.id,
                found.issuer.as_str(),
                found.name.as_str(),
                found.label.as_str()
            ),
            (1, "psi", "psi", "psi"),
            "{typed}"
        );
    }
    // `issuer.name`, the name with a hyphen in it.
    let asked = find(703, "mybank.usd-savings").unwrap();
    assert!(
        query_of(&asked).contains(r#"tokenByName(issuer: "mybank", name: "usd-savings")"#),
        "{}",
        query_of(&asked)
    );
    let found: Option<api::TokenInfo> = answered(
        703,
        &asked,
        &format!(
            r#"{{"data":{{"tokenByName":{}}}}}"#,
            token_json(5, "mybank", r#""usd-savings""#)
        ),
    );
    assert_eq!(found.unwrap().label, "mybank.usd-savings");
    // No such token: none, and not a refusal.
    let asked = find(704, "alice.gold").unwrap();
    let found: Option<api::TokenInfo> = answered(704, &asked, r#"{"data":{"tokenByName":null}}"#);
    assert!(found.is_none());
    // By its number, however written: a token its issuer has not named
    // is `issuer.#number`.
    for (request, typed) in [(705, "alice.#3"), (706, "3"), (707, "#3")] {
        let asked = find(request, typed).unwrap();
        assert!(
            query_of(&asked).contains("token(tokenId: 3)"),
            "{typed}: {}",
            query_of(&asked)
        );
        let found: Option<api::TokenInfo> = answered(
            request,
            &asked,
            &format!(
                r#"{{"data":{{"token":{}}}}}"#,
                token_json(3, "alice", "null")
            ),
        );
        let found = found.expect(typed);
        assert_eq!(
            (found.id, found.name.as_str(), found.label.as_str()),
            (3, "", "alice.#3"),
            "{typed}"
        );
    }
    // Not a token's name: refused, and the node is not asked.
    // In words that fit a token (never "Not an account name"); the number
    // 0 is a number, of no token.
    const NOT_A_TOKEN: &str =
        "That is not a token. Write what it is called, like psi or alice.gold, or its number.";
    for (request, typed, said) in [
        (710, "0", "There is no token 0"),
        (711, "", NOT_A_TOKEN),
        (712, "alice.", NOT_A_TOKEN),
        (713, "not a name", NOT_A_TOKEN),
        (714, "not_an_account.gold", NOT_A_TOKEN),
    ] {
        assert_eq!(find(request, typed).expect_err(typed), said, "{typed}");
    }

    // THE TOKEN FIELD OF A FORM takes the same.
    let form = |request: u64, typed: &str| {
        asks_node(
            request,
            "form",
            psio::to_pssz(&(api::Draft {
                account: "bob".into(),
                amount: "1".into(),
                token_text: typed.into(),
                ..api::Draft::of(api::draft::SEND)
            },)),
        )
    };
    let field = |form: &api::Form| {
        let token = form.fields.iter().find(|f| f.name == "token").unwrap();
        (form.draft.token, token.problem.clone())
    };
    for (request, typed) in [(720, "psi"), (721, "PSI")] {
        let asked = form(request, typed).unwrap();
        assert!(
            query_of(&asked).contains(r#"tokenByName(issuer: "psi", name: "psi")"#),
            "{typed}: {}",
            query_of(&asked)
        );
        let shown: api::Form = answered(
            request,
            &asked,
            &format!(
                r#"{{"data":{{"tokenByName":{}}}}}"#,
                token_json(1, "psi", r#""psi""#)
            ),
        );
        assert_eq!(field(&shown), (1, String::new()), "{typed}");
    }
    let asked = form(722, "mybank.usd-savings").unwrap();
    let shown: api::Form = answered(722, &asked, r#"{"data":{"tokenByName":null}}"#);
    assert_eq!(field(&shown), (0, "There is no such token.".to_string()));
    for (typed, request) in [("0", 730), ("alice.", 731), ("not a name", 732)] {
        // (Answered at once: nothing is asked of the node.)
        broker::request(
            plugin,
            VIEW,
            request,
            "form",
            psio::to_pssz(&(api::Draft {
                account: "bob".into(),
                amount: "1".into(),
                token_text: typed.into(),
                ..api::Draft::of(api::draft::SEND)
            },)),
        );
        let out = sent();
        assert!(out.iter().all(|e| e.method != "query"), "{typed}");
        let reply = out
            .into_iter()
            .find(|e| e.in_reply_to == Some(request))
            .expect("a reply");
        assert_eq!(reply.method, OK, "{typed}");
        let shown: api::Form = psio::from_pssz(&reply.body).unwrap();
        assert_eq!(
            field(&shown),
            // (The refusal's own words: one sentence for both.)
            (0, NOT_A_TOKEN.to_string()),
            "{typed}"
        );
        assert!(!shown.ready, "{typed}");
    }
}

/// `issuer.#number` names the token of that number ONLY where its issuer
/// is that issuer: written with another account it is refused in words
/// that say what the token of that number is, by `find_token` and in a
/// form's token field alike.
#[test]
fn a_number_written_with_an_issuer_is_that_issuers_token_or_it_is_refused() {
    let subscription = start();
    answer(subscription, 40);
    let find = |request: u64, text: &str| {
        asks_node(request, "find_token", psio::to_pssz(&(text.to_string(),)))
    };
    // What the node's answer is replied with, where that is a refusal.
    let refused = |request: u64, asked: &Envelope, json: &str| -> String {
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(&json.as_bytes().to_vec()),
        );
        let reply = sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(request))
            .expect("a reply");
        assert_eq!(reply.method, ERROR, "answered, not refused");
        psio::from_pssz::<String>(&reply.body).unwrap()
    };
    let token_3 = format!(
        r#"{{"data":{{"token":{}}}}}"#,
        token_json(3, "alice", "null")
    );
    let token_5 = format!(
        r#"{{"data":{{"token":{}}}}}"#,
        token_json(5, "mybank", r#""usd-savings""#)
    );
    const NOT_BOBS: &str = "bob.#3 is not a token: token 3 is alice.#3.";
    const NOT_PSIS: &str = "psi.#5 is not a token: token 5 is mybank.usd-savings.";

    // The issuer written is the token's: found, named or not.
    let asked = find(800, "alice.#3").unwrap();
    let found: Option<api::TokenInfo> = answered(800, &asked, &token_3);
    assert_eq!(found.unwrap().label, "alice.#3");
    let asked = find(801, "Mybank.#5").unwrap();
    let found: Option<api::TokenInfo> = answered(801, &asked, &token_5);
    assert_eq!(found.unwrap().label, "mybank.usd-savings");
    // Another account written before the number: refused, with what the
    // token of that number is.
    let asked = find(802, "bob.#3").unwrap();
    assert!(query_of(&asked).contains("token(tokenId: 3)"));
    assert_eq!(refused(802, &asked, &token_3), NOT_BOBS);
    let asked = find(803, "psi.#5").unwrap();
    assert_eq!(refused(803, &asked, &token_5), NOT_PSIS);
    // No token of that number: none, as for any number.
    let asked = find(804, "bob.#9").unwrap();
    let found: Option<api::TokenInfo> = answered(804, &asked, r#"{"data":{"token":null}}"#);
    assert!(found.is_none());
    // The number alone says nothing of the issuer.
    let asked = find(805, "#3").unwrap();
    let found: Option<api::TokenInfo> = answered(805, &asked, &token_3);
    assert_eq!(found.unwrap().id, 3);
    // The issuer written has to be an account's name.
    assert_eq!(
        find(806, "not_an_account.#3").unwrap_err(),
        "That is not a token. Write what it is called, like psi or alice.gold, or its number."
    );

    // THE TOKEN FIELD OF A FORM: the same reading, and the refusal is the
    // field's problem; the form names no token and is not ready.
    let form = |request: u64, typed: &str| {
        asks_node(
            request,
            "form",
            psio::to_pssz(&(api::Draft {
                account: "bob".into(),
                amount: "1".into(),
                token_text: typed.into(),
                ..api::Draft::of(api::draft::SEND)
            },)),
        )
    };
    let field = |form: &api::Form| {
        let token = form.fields.iter().find(|f| f.name == "token").unwrap();
        (form.draft.token, token.problem.clone())
    };
    let asked = form(810, "alice.#3").unwrap();
    let shown: api::Form = answered(810, &asked, &token_3);
    // (The token is found: what the field says is of the token itself.)
    assert_eq!(
        field(&shown),
        (
            3,
            "You have no alice.#3 as of block 40. Choose a token you hold.".to_string()
        )
    );
    let asked = form(811, "bob.#3").unwrap();
    let shown: api::Form = answered(811, &asked, &token_3);
    assert_eq!(field(&shown), (0, NOT_BOBS.to_string()));
    assert!(!shown.ready);
    let asked = form(812, "psi.#5").unwrap();
    let shown: api::Form = answered(812, &asked, &token_5);
    assert_eq!(field(&shown), (0, NOT_PSIS.to_string()));
    assert!(!shown.ready);
}

#[test]
fn an_issuer_names_a_token_in_small_letters_and_a_text_that_is_no_name_is_refused_in_words() {
    use psibase::services::token_types::{Precision, Quantity, TokenName};
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    let pack = tokens::Wrapper::pack;
    let name = |text: &str| TokenName::from_exact(text).unwrap();
    const BAD_FORM: &str = "A token's name is 1 to 18 letters, digits and hyphens, starting with a letter, with no two hyphens together.";
    const DOES_NOT_FIT: &str = "That name is too long to store: a name is kept in 64 bits, and this one needs more. Try a shorter one.";
    // (Well-formed, and its code needs more than 64 bits.)
    const LONG: &str = "q9q9q9q9q9q9q9q9q9";
    assert!(TokenName::from_exact(LONG).is_none());

    // A NEW TOKEN WITH ITS NAME: what was typed is put in small letters,
    // and the action carries the name's code.
    let create = |request: u64, typed: &str| {
        submitted(
            request,
            "create_named",
            psio::to_pssz(&(typed.to_string(), 2u8, "1000".to_string(), false, 0u8)),
        )
    };
    assert_eq!(
        create(50, " Usd-Savings ").unwrap(),
        [(
            method!("createNamed"),
            pack()
                .createNamed(
                    Precision::new(2).unwrap(),
                    Quantity::new(100_000),
                    tokens::TokenSettings::NONE,
                    tokens::Proxies::NONE,
                    name("usd-savings")
                )
                .rawData
                .to_vec()
        )]
    );
    // What the command says it does names the token as it will be called.
    let requests: Connection<api::Request> =
        call("requests", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert!(
        requests
            .edges
            .iter()
            .any(|e| e.node.what == "create the token alice.usd-savings: 2 decimals, at most 1000"),
        "{:?}",
        requests
            .edges
            .iter()
            .map(|e| &e.node.what)
            .collect::<Vec<_>>()
    );
    for (request, bad) in [
        (51, ""),
        (52, "1usd"),
        (53, "usd savings"),
        (54, "usd--savings"),
        (55, "alice.usd"),
        (56, "abcdefghijklmnopqrs"),
    ] {
        assert_eq!(create(request, bad).unwrap_err(), BAD_FORM, "{bad}");
    }
    assert_eq!(create(57, LONG).unwrap_err(), DOES_NOT_FIT);

    // A NAME FOR A TOKEN THAT HAS NONE (token 7, alice's).
    let set = |request: u64, typed: &str| {
        broker::request(
            plugin,
            VIEW,
            request,
            "set_issuer_name",
            psio::to_pssz(&(7u32, typed.to_string())),
        );
        let out = sent();
        // (Token 7 is not in the wallet's tables: its details are asked for.)
        let asked = one(out, "query");
        assert!(query_of(&asked).contains("token(tokenId: 7)"));
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(
                &format!(
                    r#"{{"data":{{"token":{}}}}}"#,
                    token_json(7, "alice", "null")
                )
                .into_bytes(),
            ),
        );
        let out = sent();
        match out.iter().find(|e| e.method == "submit") {
            Some(submit) => Ok(psio::from_pssz::<args::submit>(&submit.body)
                .unwrap()
                .actions
                .into_iter()
                .map(|a| (a.method, a.data))
                .collect::<Vec<_>>()),
            None => Err(psio::from_pssz::<String>(
                &out.iter()
                    .find(|e| e.in_reply_to == Some(request))
                    .expect("a reply")
                    .body,
            )
            .unwrap()),
        }
    };
    assert_eq!(
        set(60, "GOLD").unwrap(),
        [(
            method!("setName"),
            pack().setName(7, name("gold")).rawData.to_vec()
        )]
    );
    let requests: Connection<api::Request> =
        call("requests", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert!(
        requests
            .edges
            .iter()
            .any(|e| e.node.what == "name alice.#7 alice.gold, for good"),
        "{:?}",
        requests
            .edges
            .iter()
            .map(|e| &e.node.what)
            .collect::<Vec<_>>()
    );
    assert_eq!(set(61, "go ld").unwrap_err(), BAD_FORM);
    assert_eq!(set(62, "7up").unwrap_err(), BAD_FORM);
    assert_eq!(set(63, LONG).unwrap_err(), DOES_NOT_FIT);
}

/// A TOKEN THAT KEEPS NO RECORD OF ITS TRANSFERS IS A STATE, NOT A
/// FAILURE: its issuer's read of every transfer answers `kept` false, and
/// the node is not asked at all while the token's settings say so; with
/// the record kept the node is asked and its page answered; and where the
/// node says the record is not kept (the setting went off since the
/// plugin read it) that is the state too. (The node's refusal was read
/// as a broken answer: "invalid type: null, expected struct
/// HistoryJson".)
#[test]
fn a_token_that_keeps_no_record_of_its_transfers_says_so_and_is_not_asked() {
    let subscription = start();
    answer(subscription, 40);
    let ask = |request: u64| -> (Vec<Envelope>, u64) {
        broker::request(
            plugin,
            VIEW,
            request,
            "token_history",
            psio::to_pssz(&(1u32, Page::first(10))),
        );
        (sent(), request)
    };
    let replied = |out: &[Envelope], request: u64| -> api::TokenHistory {
        let reply = out
            .iter()
            .find(|e| e.in_reply_to == Some(request))
            .expect("a reply");
        assert_eq!(
            reply.method,
            OK,
            "{:?}",
            psio::from_pssz::<String>(&reply.body)
        );
        psio::from_pssz(&reply.body).unwrap()
    };
    // The token lets its issuer see all and keeps no record (settings
    // 16): answered at once, with nothing asked of the node.
    block(
        subscription,
        41,
        vec![Event::TokenFlagsSet {
            token: 1,
            flags: 16,
        }],
    );
    let (out, request) = ask(50);
    assert!(
        out.iter()
            .all(|e| e.method != "read_at" && e.method != "query"),
        "the node was asked: {:?}",
        out.iter().map(|e| &e.method).collect::<Vec<_>>()
    );
    assert_eq!(replied(&out, request), api::TokenHistory::default());
    assert!(!api::TokenHistory::default().kept);

    // The record is turned on (24): the node is asked, and its page is
    // the answer.
    block(
        subscription,
        42,
        vec![Event::TokenFlagsSet {
            token: 1,
            flags: 24,
        }],
    );
    let answered_with = |request: u64, body: &str| -> api::TokenHistory {
        let (out, request) = ask(request);
        let asked = one(out, "read_at");
        let query = String::from_utf8(
            psio::from_pssz::<args::read_at>(&asked.body)
                .unwrap()
                .request
                .body,
        )
        .unwrap();
        assert!(
            query.contains("tokenHistory(user: \"alice\", tokenId: 1"),
            "{query}"
        );
        let answer = psibase_client_plugin::stamp::Stamped {
            body: body.as_bytes().to_vec(),
            block: Some(psibase_client_plugin::stamp::Stamp {
                number: 42,
                id: "ab".repeat(32),
            }),
        };
        broker::reply(plugin, asked.request, OK, psio::to_pssz(&answer));
        replied(&sent(), request)
    };
    let page = r#"{"data":{"tokenHistory":{"edges":[
      {"cursor":"7669584326409289730","node":{"seq":"7669584326409289730","transfer":{"time":"2026-12-03T10:00:02Z","tokenId":1,"from":{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"},"to":{"trustee":"carol","beneficiary":"carol","kind":0,"tag":"0"},"amount":"50000","flags":0,"memo":"rent","by":"bob","waited":null}}}
    ],"pageInfo":{"hasPreviousPage":false,"endCursor":"7669584326409289730"}},"headBlock":42}}"#;
    let kept = answered_with(51, page);
    assert!(kept.kept);
    assert_eq!(kept.rows.edges.len(), 1);
    assert_eq!(
        (
            kept.rows.edges[0].node.memo.as_str(),
            kept.rows.edges[0].node.seq
        ),
        ("rent", 7669584326409289730)
    );
    // The node says it is not kept: the state, not an error.
    let refused = format!(
        r#"{{"data":{{"tokenHistory":null,"headBlock":42}},"errors":[{{"message":"{}","path":["tokenHistory"]}}]}}"#,
        tokens_core::log::NO_HISTORY
    );
    assert_eq!(answered_with(52, &refused), api::TokenHistory::default());
}

/// THE ISSUER TURNS THE RECORD ON AND OFF with one action,
/// `setHistory(token, on)`; and a token created to let its issuer see all
/// is created KEEPING it (settings 16 and 8 in the one creating action):
/// what the issuer is to see is every transfer, and only a kept record
/// has them.
#[test]
fn the_record_of_transfers_is_kept_from_creation_and_turned_on_and_off_by_one_action() {
    use psibase::services::token_types::{Precision, Quantity, TokenName};
    use psibase::ServiceWrapper;
    let subscription = start();
    answer(subscription, 40);
    let pack = tokens::Wrapper::pack;
    for (request, on) in [(50u64, true), (51, false)] {
        assert_eq!(
            submitted(request, "set_history", psio::to_pssz(&(1u32, on))).unwrap(),
            [(
                method!("setHistory"),
                pack().setHistory(1, on).rawData.to_vec()
            )],
            "{on}"
        );
    }
    let sees_and_keeps = tokens::TokenSettings(16 | 8);
    assert_eq!(
        sees_and_keeps,
        tokens::TokenSettings(
            tokens::TokenSettings::ISSUER_SEES_ALL.0 | tokens::TokenSettings::KEEPS_HISTORY.0
        )
    );
    let places = Precision::new(2).unwrap();
    assert_eq!(
        submitted(
            60,
            "create_with",
            psio::to_pssz(&(2u8, "1000".to_string(), true))
        )
        .unwrap(),
        [(
            method!("createWith"),
            pack()
                .createWith(
                    places,
                    Quantity::new(100_000),
                    sees_and_keeps,
                    tokens::Proxies::NONE
                )
                .rawData
                .to_vec()
        )]
    );
    assert_eq!(
        submitted(
            61,
            "create_named",
            psio::to_pssz(&("gold".to_string(), 2u8, "1000".to_string(), true, 0u8))
        )
        .unwrap(),
        [(
            method!("createNamed"),
            pack()
                .createNamed(
                    places,
                    Quantity::new(100_000),
                    sees_and_keeps,
                    tokens::Proxies::NONE,
                    TokenName::from_exact("gold").unwrap()
                )
                .rawData
                .to_vec()
        )]
    );
    // A token that may be proxied lets its issuer see all: its record is
    // kept from the start as well.
    assert_eq!(
        submitted(
            63,
            "create_proxied",
            psio::to_pssz(&(2u8, "1000".to_string(), 1u8))
        )
        .unwrap(),
        [(
            method!("createWith"),
            pack()
                .createWith(
                    places,
                    Quantity::new(100_000),
                    sees_and_keeps,
                    tokens::Proxies(1)
                )
                .rawData
                .to_vec()
        )]
    );
    // A token that does not let its issuer see all keeps none.
    assert_eq!(
        submitted(
            62,
            "create_named",
            psio::to_pssz(&("silver".to_string(), 2u8, "1000".to_string(), false, 0u8))
        )
        .unwrap()[0]
            .1,
        pack()
            .createNamed(
                places,
                Quantity::new(100_000),
                tokens::TokenSettings::NONE,
                tokens::Proxies::NONE,
                TokenName::from_exact("silver").unwrap()
            )
            .rawData
            .to_vec()
    );
}

// ---------------------------------------------------------------------
// THE MOST OF A KIND, AND OF A STEP (`api::events::MAX_OF_A_KIND`,
// `MOST_OF_A_STEP`). A step says a token, a balance and a token's escrows
// one by one up to the most of a kind; where more of a kind changed, ONE
// event that names none stands where its single ones would, and none of
// them is said. Each kind is counted for itself.

const MOST: u32 = api::events::MAX_OF_A_KIND as u32;

/// A plugin of its own for one case: what a plugin holds is its thread's.
fn fresh<R: Send>(case: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| scope.spawn(case).join())
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// A token's record as the node answers it: `issuer`'s, called `t<id>`.
fn token_of(id: u32, issuer: &str) -> String {
    format!(
        r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{issuer}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"t{id}"}}"#
    )
}

/// What the node answers the wallet query for alice with these balances of
/// her own (a token, its units), every token `issuer`'s.
fn wallet_of(issuer: &str, rows: impl IntoIterator<Item = (u32, u64)>) -> String {
    let edges: Vec<String> = rows
        .into_iter()
        .map(|(id, units)| {
            format!(
                r#"{{"node":{{"tokenId":{id},"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"{units}","terms":3,"orders":0,"token":{}}}}}"#,
                token_of(id, issuer)
            )
        })
        .collect();
    format!(
        r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[],"billingService":"fuel"}}}}"#,
        edges.join(",")
    )
}

/// 100.0000 of each of the tokens 1 to `n`, every one psi's.
fn wallet_of_tokens(n: u32) -> String {
    wallet_of("psi", (1..=n).map(|id| (id, 1_000_000)))
}

/// How often `event` is among what was said to the views.
fn count_of(sent: &[Envelope], event: &str) -> usize {
    events_of(sent).into_iter().filter(|e| *e == event).count()
}

/// bob pays alice 2.5000 of `token` (the transfer `n` of its second).
fn paid(token: u32, n: u64) -> Event {
    paid_of(token, n, 25000)
}

/// bob pays alice `units` of `token` (the transfer `n` of its second).
fn paid_of(token: u32, n: u64, units: u64) -> Event {
    let (alice, bob) = (account("alice"), account("bob"));
    Event::Transferred {
        token,
        seq: (1_800_000_000 << 32) | n,
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr::own(alice),
        amount: units,
        to_terms: 0,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: bob,
    }
}

fn settings(token: u32, flags: u8) -> Event {
    Event::TokenFlagsSet { token, flags }
}

fn balances_held() -> Connection<api::BalanceLine> {
    call("balances", psio::to_pssz(&(Page::first(100),))).unwrap()
}

#[test]
fn the_first_answer_says_each_token_and_each_balance_up_to_the_most_of_a_kind_and_one_event_a_kind_past_it(
) {
    // Exactly the most of each kind: every token and every line is said.
    fresh(|| {
        let subscription = start();
        let out = answer_with(subscription, 40, &wallet_of_tokens(MOST));
        assert_eq!(
            [
                "token_changed",
                "many_tokens_changed",
                "balance_changed",
                "many_balances_changed",
                "synced"
            ]
            .map(|event| count_of(&out, event)),
            [MOST as usize, 0, MOST as usize, 0, 1]
        );
        assert_eq!(events_of(&out).len(), 2 * MOST as usize + 1);
    });

    // One more of each: one event a kind, where its single ones stood,
    // and none of them.
    let subscription = start();
    let out = answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
    assert_eq!(
        events_of(&out),
        ["many_tokens_changed", "many_balances_changed", "synced"]
    );
    // The two carry nothing: they are read as the interface declares them.
    psio::from_pssz::<api::events::api::args::many_tokens_changed>(
        &one(out.clone(), "many_tokens_changed").body,
    )
    .unwrap();
    psio::from_pssz::<api::events::api::args::many_balances_changed>(
        &one(out, "many_balances_changed").body,
    )
    .unwrap();
    // What a view reads anew, by the call it read with at its start, is
    // every line the plugin holds.
    let held = balances_held();
    assert_eq!(held.edges.len(), MOST as usize + 1);
    assert!(
        held.edges.iter().all(|e| e.node.amount == "100.0000"),
        "{:?}",
        held.edges
            .iter()
            .map(|e| &e.node.amount)
            .collect::<Vec<_>>()
    );
}

#[test]
fn more_balances_than_the_most_in_one_block_are_one_event_and_the_other_kinds_are_said_one_by_one()
{
    let subscription = start();
    answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
    let counts = |out: &[Envelope]| {
        [
            "balance_changed",
            "many_balances_changed",
            "token_changed",
            "many_tokens_changed",
        ]
        .map(|event| count_of(out, event))
    };

    // bob pays alice in exactly the most tokens, and two tokens' settings
    // change: each line is said, and each of the two tokens.
    let mut events: Vec<Event> = (1..=MOST).map(|token| paid(token, token as u64)).collect();
    events.extend([settings(1, 16), settings(2, 16)]);
    let out = block(subscription, 41, events);
    assert_eq!(counts(&out), [MOST as usize, 0, 2, 0]);

    // In one token more: ONE event for the balances and no line; the two
    // tokens are said one by one, each kind in its place.
    let mut events: Vec<Event> = (1..=MOST + 1)
        .map(|token| paid(token, 1000 + token as u64))
        .collect();
    events.extend([settings(1, 24), settings(2, 24)]);
    let out = block(subscription, 42, events);
    assert_eq!(counts(&out), [0, 1, 2, 0]);
    // (Before the step, the notices of the payments: the most of them and
    // one that counts the rest, tested for itself below.)
    let step: Vec<&str> = events_of(&out)
        .into_iter()
        .filter(|event| *event != "notice")
        .collect();
    assert_eq!(
        step,
        [
            "history_changed",
            "token_changed",
            "token_changed",
            "many_balances_changed",
            "synced"
        ]
    );
    // Read anew, every line is as the plugin holds it: paid twice, and
    // the last token once.
    let held = balances_held();
    let amounts: Vec<(u32, &str)> = held
        .edges
        .iter()
        .map(|e| (e.node.token.id, e.node.amount.as_str()))
        .collect();
    let expected: Vec<(u32, &str)> = (1..=MOST + 1)
        .map(|id| (id, if id <= MOST { "105.0000" } else { "102.5000" }))
        .collect();
    assert_eq!(amounts, expected);
}

#[test]
fn lines_that_went_are_counted_with_lines_that_changed() {
    // The wallet is read anew and holds its first token only, as it was:
    // the most lines went, and each is said.
    fresh(|| {
        let subscription = start();
        answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
        let out = answer_with(subscription, 41, &wallet_of_tokens(1));
        assert_eq!(
            ["balance_changed", "many_balances_changed"].map(|event| count_of(&out, event)),
            [MOST as usize, 0]
        );
    });

    // The same, and the line that stayed changed too: one more than the
    // most of the one kind, so the one event.
    let subscription = start();
    answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
    let out = answer_with(subscription, 41, &wallet_of("psi", [(1, 2_000_000)]));
    assert_eq!(
        ["balance_changed", "many_balances_changed"].map(|event| count_of(&out, event)),
        [0, 1]
    );
    let held = balances_held();
    assert_eq!(
        held.edges
            .iter()
            .map(|e| (e.node.token.id, e.node.amount.as_str()))
            .collect::<Vec<_>>(),
        [(1, "200.0000")]
    );
}

#[test]
fn escrows_of_more_tokens_than_the_most_in_one_block_are_one_event() {
    // alice sends carol 1.0000 of each of `n` tokens, to be acknowledged.
    let sent_to_wait = |n: u32| -> Vec<Event> {
        (1..=n)
            .map(|token| waits(token, "alice", "carol", 0x100 + token as u64, 10_000))
            .collect()
    };
    let counts = |out: &[Envelope]| {
        [
            "escrow_changed",
            "many_escrows_changed",
            "token_changed",
            "many_tokens_changed",
        ]
        .map(|event| count_of(out, event))
    };

    // In exactly the most tokens: each token's escrows are said.
    fresh(|| {
        let subscription = start();
        answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
        let mut events = sent_to_wait(MOST);
        events.push(settings(1, 16));
        let out = block(subscription, 41, events);
        assert_eq!(counts(&out), [MOST as usize, 0, 1, 0]);
    });

    // In one more: the one event, and no token's own. (The balances are
    // one more than the most too; the token whose setting changed is said
    // by itself.)
    let subscription = start();
    answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
    let mut events = sent_to_wait(MOST + 1);
    events.push(settings(1, 16));
    let out = block(subscription, 41, events);
    assert_eq!(
        events_of(&out),
        [
            "history_changed",
            "token_changed",
            "many_balances_changed",
            "many_escrows_changed",
            "synced"
        ]
    );
    // Read anew, by the call a view has: every transfer that waits.
    let waiting: Connection<api::PendingTransfer> =
        call("waiting", psio::to_pssz(&(Page::first(100),))).unwrap();
    assert_eq!(waiting.edges.len(), MOST as usize + 1);
}

/// Answers the read of the tokens alice issues, asked at the first look:
/// the tokens 1 to `n`, as the wallet has them.
fn issued_list_read(n: u32) {
    broker::request(
        plugin,
        VIEW,
        930,
        "issued_tokens",
        psio::to_pssz(&(Page::first(10),)),
    );
    let asked = one(sent(), "read_at");
    let edges: Vec<String> = (1..=n)
        .map(|id| format!(r#"{{"node":{}}}"#, token_of(id, "alice")))
        .collect();
    let list = psibase_client_plugin::stamp::Stamped {
        body: format!(
            r#"{{"data":{{"issuedTokens":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}}}}}}"#,
            edges.join(",")
        )
        .into_bytes(),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: 40,
            id: "ab".repeat(32),
        }),
    };
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&list));
    sent();
}

/// `issued_changed` names no token: a step in which the details of several
/// of the tokens the user issues changed says it ONCE, with every row
/// written before it.
#[test]
fn a_step_that_changes_several_of_the_users_issued_tokens_says_so_once() {
    let subscription = start();
    answer_with(
        subscription,
        40,
        &wallet_of("alice", (1..=3).map(|id| (id, 1_000_000))),
    );
    issued_list_read(3);
    let out = block(
        subscription,
        41,
        (1..=3).map(|token| settings(token, 16)).collect(),
    );
    assert_eq!(
        events_of(&out),
        [
            "issued_changed",
            "token_changed",
            "token_changed",
            "token_changed",
            "synced"
        ]
    );
    let list: Connection<api::TokenInfo> =
        call("issued_tokens", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(
        list.edges
            .iter()
            .map(|e| (e.node.id, e.node.issuer_sees_all))
            .collect::<Vec<_>>(),
        [(1, true), (2, true), (3, true)]
    );
}

/// The texts of the notices among what was said, in the order said.
fn notices_said(sent: &[Envelope]) -> Vec<String> {
    sent.iter()
        .filter(|e| e.to == VIEWS && e.method == "notice")
        .map(|e| {
            psio::from_pssz::<api::events::api::args::notice>(&e.body)
                .unwrap()
                .text
        })
        .collect()
}

/// Units of a token of four places, as the wallet writes them.
fn written(units: u64) -> String {
    format!("{}.{:04}", units / 10_000, units % 10_000)
}

/// THE NOTICES OF ONE UPDATE'S EVENTS HAVE THE MOST OF A KIND TOO: that
/// many are said, in the order the events have, and where the events
/// gave more ONE more notice counts those that were not said, in words
/// that are read by themselves. They come before the step: every event
/// of the step follows the last notice. (The fault this catches: a
/// notice for each of a block's payments however many, so that whoever
/// carries the events to a view carries those and not the step's
/// `synced`.)
#[test]
fn the_notices_of_a_block_are_said_up_to_the_most_and_one_more_counts_the_rest() {
    // bob pays alice: the payment k is k units, in the token `token(k)`.
    let payments = |n: u64, token: &dyn Fn(u64) -> u32| -> Vec<Event> {
        (1..=n).map(|k| paid_of(token(k), k, k)).collect()
    };
    // What the notice of the payment k says: bob's payments are told in
    // the order they were made.
    let told = |k: u64, token: u32| format!("You received {} psi.t{token} from bob", written(k));
    let most = MOST as u64;
    let after = |out: &[Envelope], notices: usize| -> Vec<String> {
        let events = events_of(out);
        assert!(
            events[..notices].iter().all(|event| *event == "notice"),
            "{events:?}"
        );
        events[notices..].iter().map(|e| e.to_string()).collect()
    };

    // Exactly the most, one in each of as many tokens: each is said, and
    // no notice counts anything. Then the step: each line by itself.
    fresh(|| {
        let subscription = start();
        answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
        let out = block(subscription, 41, payments(most, &|k| k as u32));
        let said: Vec<String> = (1..=most).map(|k| told(k, k as u32)).collect();
        assert_eq!(notices_said(&out), said);
        let mut step = vec!["history_changed".to_string()];
        step.extend((0..most).map(|_| "balance_changed".to_string()));
        step.push("synced".to_string());
        assert_eq!(after(&out, MOST as usize), step);
    });

    // One more: the most are said, and one more notice says that one was
    // not, as of one: "transfer", "it". The step's own events follow: here
    // the one event for the balances, which are one more than the most too.
    fresh(|| {
        let subscription = start();
        answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
        let out = block(subscription, 41, payments(most + 1, &|k| k as u32));
        let mut said: Vec<String> = (1..=most).map(|k| told(k, k as u32)).collect();
        said.push("1 more transfer: the history has it".to_string());
        assert_eq!(notices_said(&out), said);
        assert_eq!(
            after(&out, MOST as usize + 1),
            ["history_changed", "many_balances_changed", "synced"]
        );
    });

    // Far more: ten payments in each of one token more than the most.
    // The same number of notices as for one more, the first of the block
    // in their order, and the count of the rest, as of many: "transfers",
    // "them".
    let subscription = start();
    answer_with(subscription, 40, &wallet_of_tokens(MOST + 1));
    let tokens = most + 1;
    let token = move |k: u64| ((k - 1) % tokens) as u32 + 1;
    let out = block(subscription, 41, payments(10 * tokens, &token));
    let mut said: Vec<String> = (1..=most).map(|k| told(k, token(k))).collect();
    said.push(format!(
        "{} more transfers: the history has them",
        10 * tokens - most
    ));
    assert_eq!(
        said.last().unwrap(),
        "586 more transfers: the history has them"
    );
    assert_eq!(notices_said(&out), said);
    assert_eq!(
        after(&out, MOST as usize + 1),
        ["history_changed", "many_balances_changed", "synced"]
    );
    // What was not told one by one was taken all the same: every line
    // holds its ten payments (the payments k of the token t are t, t + 65
    // and so on: ten times t and 65 times 45 units more than before).
    let held = balances_held();
    let amounts: Vec<(u32, String)> = held
        .edges
        .iter()
        .map(|e| (e.node.token.id, e.node.amount.clone()))
        .collect();
    let expected: Vec<(u32, String)> = (1..=tokens)
        .map(|t| (t as u32, written(1_000_000 + 10 * t + tokens * 45)))
        .collect();
    assert_eq!(amounts, expected);
}

/// THE MOST OF A STEP IS FAR UNDER WHAT IS CARRIED TO ONE VIEW AT A TIME.
/// What this test needs is the number of messages a broker begins for
/// one view before it drops a notification. `psibase_broker` names no
/// such number, so the figure stands here as a constant of this test:
/// 4096. A broker that names its own gives this test the name to put in
/// the literal's place.
///
/// AND SO IS THE MOST OF ONE UPDATE: the step with what is said before it
/// for the same events (the notices, at most the most of a kind and one
/// that counts the rest; `issued_changed` twice).
#[test]
fn the_most_one_step_says_is_far_under_what_is_carried_to_one_view_at_a_time() {
    const CARRIED_IN_A_PASS: usize = 4096;
    let most = api::events::MOST_OF_A_STEP;
    assert_eq!(most, 3 * MOST as usize + 4);
    // Far under: a sixteenth at most.
    assert!(most * 16 <= CARRIED_IN_A_PASS, "{most}");
    // With the notices and the two before the step: a fifteenth at most.
    // (Not a sixteenth: 16 times 263 is 4208.)
    let whole = api::events::MOST_OF_AN_UPDATE;
    assert_eq!(whole, most + (MOST as usize + 1) + 2);
    assert!(whole * 15 <= CARRIED_IN_A_PASS, "{whole}");

    // A step in which each of the three kinds is at its most and every
    // event that is said once is said (but the liveness, whose state
    // changes in no step played here): alice issues the tokens, sends
    // carol 1.0000 of each of the most of them to wait, and the settings
    // of each of those change. And bob pays alice twice in each of those
    // tokens: twice the most of notices are due.
    let said = |out: &[Envelope]| out.iter().filter(|e| e.to == VIEWS).count();
    let subscription = start();
    answer_with(
        subscription,
        40,
        &wallet_of("alice", (1..=MOST + 1).map(|id| (id, 1_000_000))),
    );
    issued_list_read(MOST + 1);
    let step = |n: u32, flags: u8, tag: u64| -> Vec<Event> {
        (1..=n)
            .map(|token| settings(token, flags))
            .chain((1..=n).map(|token| waits(token, "alice", "carol", tag + token as u64, 10_000)))
            .collect()
    };
    let mut events = step(MOST, 16, 0x100);
    events.extend((1..=2 * MOST).map(|n| paid((n - 1) % MOST + 1, n as u64)));
    let out = block(subscription, 41, events);
    assert_eq!(
        [
            "notice",
            "issued_changed",
            "history_changed",
            "token_changed",
            "balance_changed",
            "escrow_changed",
            "synced"
        ]
        .map(|event| count_of(&out, event)),
        [
            MOST as usize + 1,
            1,
            1,
            MOST as usize,
            MOST as usize,
            MOST as usize,
            1
        ]
    );
    // The notices first, the one that counts the rest last of them; then
    // the step, which is within its own most.
    let notices = notices_said(&out);
    assert!(events_of(&out)[..notices.len()]
        .iter()
        .all(|event| *event == "notice"));
    assert_eq!(
        notices.last().unwrap(),
        &format!("{MOST} more transfers: the history has them")
    );
    assert_eq!(said(&out) - notices.len(), 3 * MOST as usize + 3);
    assert!(said(&out) - notices.len() <= most);
    assert_eq!(said(&out), 4 * MOST as usize + 4);
    assert!(said(&out) <= whole);

    // And one in which each kind is one over its most says six.
    let out = block(subscription, 42, step(MOST + 1, 24, 0x1000));
    assert_eq!(
        events_of(&out),
        [
            "issued_changed",
            "history_changed",
            "many_tokens_changed",
            "many_balances_changed",
            "many_escrows_changed",
            "synced"
        ]
    );
    assert_eq!(said(&out), 6);
}
