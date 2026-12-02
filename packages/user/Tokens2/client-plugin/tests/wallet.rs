//! The client plugin without a node and without a host: the broker's
//! messages are delivered by hand (`rt::testing`) and what the plugin sends
//! is read back.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{Connection, Page};
use tokens2_client_plugin::api::{self, sync};
use tokens2_client_plugin::__dispatcher as plugin;
use tokens2_core::events::{self, Audience, Event};
use tokens2_core::ledger::Addr;

const VIEW: &str = "tokens2/view";

fn account(name: &str) -> u64 {
    tokens2_client_plugin::logic::account_value(name).unwrap()
}

/// An event as a subscriber is sent it: the body, with the emitting service
/// written in as the node does.
fn body(event: Event) -> Vec<u8> {
    let packed = events::pack(&Audience::Public, &event);
    let (_, body) = events::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&account("tokens2").to_le_bytes());
    body
}

/// What the node answers the wallet query: the first page of each of the
/// account's four lists, each row with its token, and the watched tokens.
const SNAPSHOT: &str = r#"{"data":{
  "holdings":{"edges":[{"node":{"tokenId":1,"own":"1000000","heldForOthers":"0","heldForMe":"0","state":0,"claimable":[],
    "token":{"id":1,"precision":4,"flags":0,"nft":1,"issued":"10000000","burned":"0","maxIssued":"1000000000","iconHash":null,"symbol":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldForMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "waitingForMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "waitingFromMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

fn sent() -> Vec<Envelope> {
    broker::sent()
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent.iter().position(|e| e.method == method).unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

fn events_of(sent: &[Envelope]) -> Vec<&str> {
    sent.iter().filter(|e| e.to == VIEWS).map(|e| e.method.as_str()).collect()
}

/// Signs alice in and answers the plugin up to its subscription. Returns
/// the subscription's request.
fn start() -> u64 {
    broker::reset();
    broker::login(plugin, "alice", "tokens2", "c0ffee");
    // First the watch list, from the host's storage: empty.
    let range = one(sent(), "table_range");
    assert_eq!(range.to, HOST);
    assert_eq!(psio::from_pssz::<args::table_range>(&range.body).unwrap().table, "Watched");
    broker::reply(plugin, range.request, OK, psio::to_pssz(&Connection::<Vec<u8>>::default()));
    // Then one subscription: the wallet query.
    let subscribe = one(sent(), "subscribe");
    let query = String::from_utf8(psio::from_pssz::<args::subscribe>(&subscribe.body).unwrap().request.body).unwrap();
    assert!(query.contains("holdings(user: \"alice\", first: 100)"), "{query}");
    subscribe.request
}

fn answer(subscription: u64, block: u32) -> Vec<Envelope> {
    let update = host::Update { block, answer: Some(SNAPSHOT.as_bytes().to_vec()), events: vec![] };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent()
}

fn block(subscription: u64, block: u32, events: Vec<Event>) -> Vec<Envelope> {
    let update = host::Update { block, answer: None, events: events.into_iter().map(body).collect() };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent()
}

fn call<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    method: &str,
    args: Vec<u8>,
) -> Result<T, String> {
    broker::request(plugin, VIEW, 900, method, args);
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(900)).expect("a reply");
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
    assert!(sent().is_empty(), "nothing is answered before the wallet is read");
    let out = answer(subscription, 40);
    assert_eq!(events_of(&out), ["token_changed", "balance_changed", "synced"]);
    let reply = out.iter().find(|e| e.in_reply_to == Some(7)).expect("the summary");
    let summary: api::Summary = psio::from_pssz(&reply.body).unwrap();
    assert_eq!((summary.user.as_str(), summary.block, summary.status.as_str(), summary.balances), ("alice", 40, sync::LIVE, 1));
}

#[test]
fn events_change_the_tables_and_say_so() {
    let subscription = start();
    answer(subscription, 40);
    let page = balances();
    assert_eq!(page.block, 40);
    assert_eq!(page.edges.len(), 1);
    assert_eq!((page.edges[0].node.amount.as_str(), page.edges[0].node.token.symbol.as_str()), ("100.0000", "psi"));

    // A block with nothing for alice: the block moves on, nothing else.
    let out = block(subscription, 41, vec![]);
    assert_eq!(events_of(&out), ["synced"]);

    // bob pays alice 2.5.
    let (alice, bob) = (account("alice"), account("bob"));
    let paid = Event::Transferred {
        token: 1,
        from: Addr::own(bob),
        from_settings: 0,
        from_has_row: false,
        to: Addr::own(alice),
        amount: 25000,
        to_settings: 0,
        to_has_row: false,
        memo: "hi".into(),
        data: vec![],
    };
    let out = block(subscription, 42, vec![paid]);
    // In words for the client's frame, that the history moved, the line.
    assert_eq!(events_of(&out), ["notice", "history_changed", "balance_changed", "synced"]);
    let told = psio::from_pssz::<api::events::api::args::notice>(&one(out.clone(), "notice").body).unwrap().text;
    assert_eq!(told, "You received 2.5000 PSI from bob: hi");
    let changed = one(out, "balance_changed");
    let line = psio::from_pssz::<api::events::api::args::balance_changed>(&changed.body).unwrap().balance;
    assert_eq!(line.amount, "102.5000");
    assert_eq!(balances().edges[0].node.amount, "102.5000");

    // alice sends carol 1, to be acknowledged: it waits in an escrow.
    let carol = account("carol");
    let waits = Event::Transferred {
        token: 1,
        from: Addr::own(alice),
        from_settings: 0,
        from_has_row: false,
        to: Addr { trustee: alice, beneficiary: carol, kind: tokens2_core::kind::PENDING, tag: 7 },
        amount: 10000,
        to_settings: 0,
        // A transfer that waits has a row of its own.
        to_has_row: true,
        memo: "wait".into(),
        data: vec![],
    };
    let out = block(subscription, 43, vec![waits]);
    assert_eq!(events_of(&out), ["history_changed", "balance_changed", "escrow_changed", "synced"]);
    let waiting: Connection<api::PendingTransfer> = call("waiting", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(waiting.edges.len(), 1);
    let transfer = &waiting.edges[0].node;
    assert_eq!((transfer.debitor.as_str(), transfer.amount.as_str(), transfer.incoming, transfer.token.as_str()), ("carol", "1.0000", false, "PSI"));
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!((summary.block, summary.waiting_from_me, summary.waiting_for_me), (43, 1, 0));
}

#[test]
fn when_the_subscription_ends_the_plugin_says_stale_and_asks_again() {
    let subscription = start();
    answer(subscription, 40);
    broker::reply(plugin, subscription, ERROR, psio::to_pssz(&"the connection dropped".to_string()));
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    // It reads its watch list and subscribes again, with no timer between.
    let range = one(out, "table_range");
    // What it holds is still answered, and says it is not current.
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!((summary.status.as_str(), summary.reason.as_str(), summary.block), (sync::STALE, "the connection dropped", 40));
    assert_eq!(balances().edges[0].node.amount, "100.0000");

    broker::reply(plugin, range.request, OK, psio::to_pssz(&Connection::<Vec<u8>>::default()));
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
    let send = psio::to_pssz(&(1u32, "bob".to_string(), "5".to_string(), "lunch".to_string(), false));
    broker::request(plugin, VIEW, 11, "send", send);
    let out = sent();
    assert_eq!(events_of(&out), ["request_changed"]);
    let submit = one(out, "submit");
    assert_eq!(submit.to, HOST);
    assert_eq!(submit.on_behalf_of, Some(11), "the transaction is on behalf of the view's request");
    let actions = psio::from_pssz::<args::submit>(&submit.body).unwrap().actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, "transfer");

    broker::reply(plugin, submit.request, OK, psio::to_pssz(&host::Applied { id: "ab".repeat(32) }));
    let out = sent();
    assert_eq!(events_of(&out), ["request_changed"]);
    let reply = out.iter().find(|e| e.in_reply_to == Some(11)).unwrap();
    assert_eq!(reply.method, OK);
    let receipt: api::Receipt = psio::from_pssz(&reply.body).unwrap();
    assert_eq!((receipt.request, receipt.transaction.len()), (1, 64));
    let requests: Connection<api::Request> = call("requests", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert_eq!(requests.edges[0].node.status, api::status::CONFIRMED);
    assert_eq!(requests.edges[0].node.what, "send 5 PSI to bob");

    // One that fails is a request that says so, and the caller's failure.
    let send = psio::to_pssz(&(1u32, "bob".to_string(), "5".to_string(), String::new(), false));
    broker::request(plugin, VIEW, 12, "send", send);
    let submit = one(sent(), "submit");
    broker::reply(plugin, submit.request, ERROR, psio::to_pssz(&"insufficient balance".to_string()));
    let out = sent();
    let reply = out.iter().find(|e| e.in_reply_to == Some(12)).unwrap();
    assert_eq!(reply.method, ERROR);
    let requests: Connection<api::Request> = call("requests", psio::to_pssz(&(Page::first(1),))).unwrap();
    assert_eq!((requests.edges[0].node.status.as_str(), requests.edges[0].node.error.as_str()), (api::status::FAILED, "insufficient balance"));
    assert!(requests.page_info.has_next_page);

    // Bad input never reaches the host.
    let send = psio::to_pssz(&(1u32, "bob".to_string(), "five".to_string(), String::new(), false));
    broker::request(plugin, VIEW, 13, "send", send);
    let out = sent();
    assert!(out.iter().all(|e| e.method != "submit"));
    assert_eq!(out.iter().find(|e| e.in_reply_to == Some(13)).unwrap().method, ERROR);
}

#[test]
fn another_apps_plugin_may_not_give_the_wallets_commands() {
    let subscription = start();
    answer(subscription, 40);
    let send = psio::to_pssz(&(1u32, "mallory".to_string(), "5".to_string(), String::new(), false));
    broker::request(plugin, "shop", 21, "send", send);
    let out = sent();
    assert!(out.iter().all(|e| e.method != "submit"));
    let reply = out.iter().find(|e| e.in_reply_to == Some(21)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body).unwrap().contains("shop may not"));
}

#[test]
fn a_list_goes_on_at_the_node_past_the_first_page() {
    // The service says alice holds more than the page it answered.
    let subscription = start();
    let first_page = SNAPSHOT.replacen(r#""pageInfo":{"hasNextPage":false}"#, r#""pageInfo":{"hasNextPage":true}"#, 1);
    let update = host::Update { block: 40, answer: Some(first_page.into_bytes()), events: vec![] };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent();
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert!(summary.more_balances && summary.balances == 1, "the count is of the first page, and says there are more");
    // The table's page ends where the table does, and says where to go on.
    let page = balances();
    assert_eq!(page.edges.len(), 1);
    assert!(page.page_info.has_next_page);
    assert_eq!(page.page_info.end_cursor, "n:0:");

    // Going on: where the node's first page ends is the node's to say...
    let next = Page::after(10, page.page_info.end_cursor.clone());
    broker::request(plugin, VIEW, 901, "balances", psio::to_pssz(&(next,)));
    let query = |envelope: &Envelope| String::from_utf8(psio::from_pssz::<args::query>(&envelope.body).unwrap().request.body).unwrap();
    let asked = one(sent(), "query");
    assert_eq!(query(&asked), r#"query { holdings(user: "alice", first: 100) { pageInfo { hasNextPage endCursor } } }"#);
    let end = br#"{"data":{"holdings":{"pageInfo":{"hasNextPage":true,"endCursor":"1"}}}}"#.to_vec();
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&end));
    // ...then the rows after it, from the same connection.
    let asked = one(sent(), "query");
    assert!(query(&asked).starts_with(r#"query { holdings(user: "alice", first: 10, after: "1") { edges { node { tokenId own "#), "{}", query(&asked));
    let rows = br#"{"data":{"holdings":{"edges":[{"node":{"tokenId":7,"own":"250","heldForOthers":"0","heldForMe":"0","state":0,"claimable":[],
        "token":{"id":7,"precision":2,"flags":0,"nft":9,"issued":"1000","burned":"0","maxIssued":"100000","iconHash":null,"symbol":"cat"}}}],
        "pageInfo":{"hasNextPage":false,"endCursor":"7"}},"tokens":[]}}"#
        .to_vec();
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&rows));
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(901)).expect("the page");
    assert_eq!(reply.method, OK, "{:?}", psio::from_pssz::<String>(&reply.body));
    let page: Connection<api::BalanceLine> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(page.edges.len(), 1);
    assert_eq!((page.edges[0].node.amount.as_str(), page.edges[0].node.token.symbol.as_str()), ("2.50", "cat"));
    assert!(!page.page_info.has_next_page);
    // What was read there is not kept: the tables hold the first page.
    assert_eq!(balances().edges.len(), 1);
    // Such a list is read forward only, and a cursor that is not the node's is not put in a query.
    let back: Result<Connection<api::BalanceLine>, String> = call("balances", psio::to_pssz(&(Page::before(10, "n:0:1"),)));
    assert!(back.unwrap_err().contains("forward"));
    let bad: Result<Connection<api::BalanceLine>, String> = call("balances", psio::to_pssz(&(Page::after(10, "n:0:1\") { x }"),)));
    assert!(bad.unwrap_err().contains("not a cursor"));
}

#[test]
fn a_node_page_with_no_row_of_the_kind_is_answered_empty_and_not_followed_in_the_same_call() {
    // What is held for alice past the tables: the escrows with rows of
    // their own, then her records (of which only those that keep an escrow
    // yield a row). A page of records that keeps none is answered as it
    // is: empty, with more to follow. One call never reads on by itself.
    let subscription = start();
    let first_page = SNAPSHOT.replacen(r#""pageInfo":{"hasNextPage":false}"#, r#""pageInfo":{"hasNextPage":true}"#, 1);
    let update = host::Update { block: 40, answer: Some(first_page.into_bytes()), events: vec![] };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent();
    let query = |envelope: &Envelope| String::from_utf8(psio::from_pssz::<args::query>(&envelope.body).unwrap().request.body).unwrap();
    let page_of = |request: u64| -> Connection<api::Held> {
        let reply = sent().into_iter().find(|e| e.in_reply_to == Some(request)).expect("the page");
        assert_eq!(reply.method, OK, "{:?}", psio::from_pssz::<String>(&reply.body));
        psio::from_pssz(&reply.body).unwrap()
    };
    let table: Connection<api::Held> = call("held_for_me", psio::to_pssz(&(Page::first(10),))).unwrap();
    assert!(table.edges.is_empty() && table.page_info.has_next_page);
    assert_eq!(table.page_info.end_cursor, "n:0:");

    // heldForMe has nothing past its first page: one query, an empty page, and on to the records.
    broker::request(plugin, VIEW, 910, "held_for_me", psio::to_pssz(&(Page::after(10, "n:0:"),)));
    let asked = one(sent(), "query");
    assert!(query(&asked).contains("heldForMe("));
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&br#"{"data":{"heldForMe":{"pageInfo":{"hasNextPage":false,"endCursor":null}}}}"#.to_vec()));
    let page = page_of(910);
    assert!(page.edges.is_empty() && page.page_info.has_next_page);
    assert_eq!(page.page_info.end_cursor, "n:1:");

    // A page of records none of which keeps an escrow: two queries, an
    // empty page with more to follow, and NO third query.
    broker::request(plugin, VIEW, 911, "held_for_me", psio::to_pssz(&(Page::after(10, "n:1:"),)));
    let asked = one(sent(), "query");
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&br#"{"data":{"holdings":{"pageInfo":{"hasNextPage":true,"endCursor":"1"}}}}"#.to_vec()));
    let asked = one(sent(), "query");
    assert!(query(&asked).contains(r#"holdings(user: "alice", first: 10, after: "1")"#));
    let rows = br#"{"data":{"holdings":{"edges":[{"node":{"tokenId":7,"own":"250","heldForOthers":"0","heldForMe":"0","state":0,"claimable":[],
        "token":{"id":7,"precision":2,"flags":0,"nft":9,"issued":"1000","burned":"0","maxIssued":"100000","iconHash":null,"symbol":"cat"}}}],
        "pageInfo":{"hasNextPage":true,"endCursor":"7"}},"tokens":[]}}"#
        .to_vec();
    broker::reply(plugin, asked.request, OK, psio::to_pssz(&rows));
    let out = sent();
    assert!(out.iter().all(|e| e.method != "query"), "the call does not read on by itself");
    let reply = out.into_iter().find(|e| e.in_reply_to == Some(911)).expect("the page");
    let page: Connection<api::Held> = psio::from_pssz(&reply.body).unwrap();
    assert!(page.edges.is_empty() && page.page_info.has_next_page);
    assert_eq!(page.page_info.end_cursor, "n:1:7");
}

/// KNOWN FAULT (the Tokens2 owner's review of pages.rs): a list is
/// continued after where the node's first page ends NOW, not after what
/// the tables hold (`View::reach`). 103 waiting transfers, the tables hold
/// 100 through key K100; five are accepted; the node's first page is now
/// all 98 with no next page, so the continuation says "no more" and
/// K101..K103 are in neither. The fix needs `logic::held_through` and
/// `logic::list_page_query` / `list_page_from_json`, which its owner adds;
/// then `beyond` starts at the view's own reach and asks nothing to learn
/// where. Until then this reproduces it.
#[test]
#[ignore = "known fault: a list is continued from the node's first page as it is now, not from the view's reach; fixed when logic.rs has held_through and list_page_query"]
fn a_list_goes_on_after_what_the_tables_hold_whatever_the_first_page_has_become() {
    let subscription = start();
    let first_page = SNAPSHOT.replacen(
        r#""waitingForMe":{"edges":[],"pageInfo":{"hasNextPage":false}}"#,
        r#""waitingForMe":{"edges":[{"node":{"tokenId":1,"trustee":"bob","beneficiary":"alice","kind":1,"tag":"00000000000000000000000000000064","amount":"10","settings":0,"memo":"","data":"",
            "token":{"id":1,"precision":4,"flags":0,"nft":1,"issued":"10000000","burned":"0","maxIssued":"1000000000","iconHash":null,"symbol":"psi"}}}],"pageInfo":{"hasNextPage":true}}"#,
        1,
    );
    assert!(first_page.contains("hasNextPage\":true") || first_page.contains(r#""hasNextPage":true"#));
    let update = host::Update { block: 40, answer: Some(first_page.into_bytes()), events: vec![] };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    sent();
    // Rows inside the held stretch went since: the node's first page is
    // now the whole list as far as IT is concerned.
    broker::request(plugin, VIEW, 920, "waiting", psio::to_pssz(&(Page::after(10, "n:0:"),)));
    let asked = one(sent(), "query");
    let text = String::from_utf8(psio::from_pssz::<args::query>(&asked.body).unwrap().request.body).unwrap();
    // Right: the first thing asked is the rows AFTER the last key the
    // tables hold, with that key as the cursor. (Wrong, today: where the
    // node's first page ends now.)
    assert!(text.contains("after:"), "the continuation starts from the view's reach, with no query to learn where: {text}");
}

#[test]
fn a_query_the_node_refuses_is_said_and_fails_the_reads_that_waited() {
    let subscription = start();
    // Reads that arrive before the first answer wait for it.
    broker::request(plugin, VIEW, 7, "summary", psio::to_pssz(&()));
    broker::request(plugin, VIEW, 8, "balances", psio::to_pssz(&(Page::first(10),)));
    assert!(sent().is_empty());
    // The node refuses the query (the host's word for it, with the node's).
    broker::reply(plugin, subscription, ERROR, psio::to_pssz(&"refused: the node refused the query (400): no field wallet".to_string()));
    let out = sent();
    // The state says so...
    let summary: api::Summary = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(7)).expect("the summary").body).unwrap();
    assert_eq!((summary.status.as_str(), summary.reason.as_str()), (sync::FAILED, "the node refused the query (400): no field wallet"));
    assert_eq!(events_of(&out), ["stale"]);
    // ...the read that waited fails, with a kind a view shows...
    let read = out.iter().find(|e| e.in_reply_to == Some(8)).expect("the read's answer");
    assert_eq!(read.method, ERROR);
    assert!(psio::from_pssz::<String>(&read.body).unwrap().starts_with("refused: the node refused the query (400)"));
    // ...and so does one made now; the summary still answers.
    let later: Result<Connection<api::BalanceLine>, String> = call("balances", psio::to_pssz(&(Page::first(10),)));
    assert!(later.unwrap_err().starts_with("refused: "));
    // The plugin asked again at once and keeps no timer: when the next
    // subscription is sent to the node is the host's schedule.
    assert!(out.iter().all(|e| e.method != "sleep"));
    let again = resubscribed(out);
    // An answer that says the query is not the service's (GraphQL errors
    // with status 200): the same, and the stream is let go of.
    let errors = br#"{"errors":[{"message":"Unknown field \"holdings\" on type \"Query\""}]}"#.to_vec();
    let update = host::Update { block: 41, answer: Some(errors), events: vec![] };
    broker::reply(plugin, again.request, NEXT, psio::to_pssz(&update));
    let out = sent();
    let cancel = one(out.clone(), "cancel");
    assert_eq!((cancel.to.as_str(), psio::from_pssz::<u64>(&cancel.body).unwrap()), (HOST, again.request));
    let summary: api::Summary = call("summary", psio::to_pssz(&())).unwrap();
    assert_eq!(summary.status, sync::FAILED);
    assert!(summary.reason.contains("Unknown field"), "{}", summary.reason);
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
    let range = one(out, "table_range");
    broker::reply(plugin, range.request, OK, psio::to_pssz(&Connection::<Vec<u8>>::default()));
    one(sent(), "subscribe")
}
