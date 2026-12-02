//! The client plugin without a node and without a host: the broker's
//! messages are delivered by hand (`rt::testing`) and what the plugin sends
//! is read back.

use ethbridge_client_plugin::api::{self, sync};
use ethbridge_client_plugin::logic;
use ethbridge_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::{Connection, Page};

const VIEW: &str = "ethbridge/view";

fn state_json(reserve: u64, active: &str) -> String {
    format!(
        r#"{{"data":{{"state":{{"config":{{"chainId":"1337","vault":"00000000000000000000000000000000000000aa","token":7,"feeBps":10,
        "publisherBps":5000,"withdrawalFee":"1000","batchSize":2,"active":{active},"reserve":"{reserve}","liability":"{reserve}","escrow":"0","paused":false}},
        "custody":[{{"index":0,"provider":"prova","address":"11"}}],"relay":{{"finalizedSlot":"64","paused":false,"reason":""}},
        "depositSelector":"13765838","claimSelector":"ddeae033","now":"1700000000"}},"accountNumber":"49158"}}}}"#
    )
}

/// What the plugin sent, without the runtime's own word to the host that
/// its state changed.
fn sent() -> Vec<Envelope> {
    broker::sent().into_iter().filter(|e| !(e.to == HOST && e.method == "card_changed")).collect()
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent.iter().position(|e| e.method == method).unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

fn events_of(sent: &[Envelope]) -> Vec<&str> {
    sent.iter().filter(|e| e.to == VIEWS).map(|e| e.method.as_str()).collect()
}

fn query_of(read: &Envelope) -> String {
    let request = match read.method.as_str() {
        "read_at" => psio::from_pssz::<args::read_at>(&read.body).unwrap().request,
        _ => psio::from_pssz::<args::read>(&read.body).unwrap().request,
    };
    String::from_utf8(request.body).unwrap()
}

/// The plugin's read of its service: `read_at` (no earlier than the block
/// its state is as of) once it holds a block, `read` before.
fn a_read(mut sent: Vec<Envelope>) -> Envelope {
    let at = sent.iter().position(|e| e.method == "read" || e.method == "read_at").unwrap_or_else(|| panic!("no read in {sent:?}"));
    sent.remove(at)
}

fn stamped(body: &str, block: u32) -> Vec<u8> {
    psio::to_pssz(&Stamped { body: body.as_bytes().to_vec(), block: Some(Stamp { number: block, id: format!("{block:064x}") }) })
}

/// Signs alice in and answers her subscription at `block`. Returns the
/// subscription's request and what the plugin sent on the answer.
fn start(block: u32) -> (u64, Vec<Envelope>) {
    broker::reset();
    ethbridge_client_plugin::forget_for_tests();
    broker::login(plugin, "alice", "ethbridge", "c0ffee");
    // One subscription: the state's query. Nothing else is asked.
    let out = sent();
    assert_eq!(out.len(), 1, "{out:?}");
    let subscribe = one(out, "subscribe");
    let query = String::from_utf8(psio::from_pssz::<args::subscribe>(&subscribe.body).unwrap().request.body).unwrap();
    assert!(query.contains("state {") && query.contains(r#"accountNumber(account: "alice")"#), "{query}");
    let update = host::Update { block, answer: Some(state_json(99_900_000, "null").into_bytes()), events: vec![] };
    broker::reply(plugin, subscribe.request, NEXT, psio::to_pssz(&update));
    (subscribe.request, sent())
}

/// Nobody signed in: one read, no subscription.
fn start_guest(block: u32) -> Vec<Envelope> {
    broker::reset();
    ethbridge_client_plugin::forget_for_tests();
    broker::login(plugin, "", "ethbridge", "c0ffee");
    let read = a_read(sent());
    assert!(!query_of(&read).contains("accountNumber"), "nobody's number is asked for");
    broker::reply(plugin, read.request, OK, stamped(&state_json(99_900_000, "null"), block));
    sent()
}

fn block(subscription: u64, block: u32, events: Vec<Vec<u8>>) -> Vec<Envelope> {
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&host::Update { block, answer: None, events }));
    sent()
}

fn call<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(method: &str, args: Vec<u8>) -> Result<T, String> {
    broker::request(plugin, VIEW, 900, method, args);
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(900)).expect("a reply");
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<T>(&reply.body).unwrap())
}

fn summary() -> api::Summary {
    call("summary", psio::to_pssz(&())).unwrap()
}

fn state_changed(reserve: u64, escrow: u64, active: Option<u64>) -> Vec<u8> {
    logic::body_of(logic::STATE_CHANGED, psio::to_pssz(&logic::StateChangedArgs { who: logic::Audience { readers: vec![], everyone: true }, reserve, escrow, active, paused: false }))
}

#[test]
fn a_signed_in_users_state_is_one_subscription_and_live() {
    let (_, out) = start(40);
    assert_eq!(events_of(&out), ["state_changed", "synced"]);
    let s = summary();
    assert_eq!((s.user.as_str(), s.sync.as_str(), s.block), ("alice", sync::LIVE, 40));
    assert_eq!(s.reserve_text, "0.99900000 ETH");
    // A summary is answered from what is held: nothing is asked of the node.
    assert!(sent().is_empty());
}

#[test]
fn the_bridges_events_are_folded_in_and_nothing_is_read_again() {
    let (subscription, _) = start(40);
    // A block with nothing of the bridge's: the block moves on.
    let out = block(subscription, 41, vec![]);
    assert_eq!(events_of(&out), ["synced"]);
    assert_eq!(summary().block, 41);
    // Somebody's withdrawal was asked for: the totals changed.
    let out = block(subscription, 42, vec![state_changed(99_900_000, 801_000, None)]);
    assert_eq!(events_of(&out), ["state_changed", "activity_changed", "synced"]);
    assert!(out.iter().all(|e| !e.method.starts_with("read") && e.method != "query"), "an event is folded in, not read after: {out:?}");
    let s = summary();
    assert_eq!((s.escrow_text.as_str(), s.block, s.sync.as_str()), ("0.00801000 ETH", 42, sync::LIVE));
    // A batch was made, and this user's withdrawal is in it.
    let who = logic::Audience { readers: vec![49158], everyone: false };
    let mine = logic::body_of(logic::WITHDRAWAL_CHANGED, psio::to_pssz(&logic::WithdrawalChangedArgs { who: who.clone(), id: 1, owner: 49158, status: 1, batch: Some(0) }));
    let batch = logic::body_of(logic::BATCH_CHANGED, psio::to_pssz(&logic::BatchChangedArgs { who: logic::Audience { readers: vec![], everyone: true }, nonce: 0, status: 0, signatures: 0, ready: false }));
    let out = block(subscription, 43, vec![mine, batch, state_changed(99_900_000, 801_000, Some(0))]);
    assert_eq!(events_of(&out), ["state_changed", "activity_changed", "synced"]);
    assert_eq!(summary().active_batch, "0");
    // A deposit of the user's was credited: said in words, for the client's frame.
    let credited = logic::body_of(logic::DEPOSIT_CREDITED, psio::to_pssz(&logic::DepositCreditedArgs { who, id: 2, owner: 49158, credited: 999_000 }));
    let out = block(subscription, 44, vec![credited]);
    assert_eq!(events_of(&out), ["notice", "activity_changed", "synced"]);
    let told = psio::from_pssz::<api::events::api::args::notice>(&one(out, "notice").body).unwrap().text;
    assert_eq!(told, "Your deposit 2 was credited: the bridge holds 0.00999000 ETH for you");
}

#[test]
fn an_event_this_version_does_not_know_makes_one_read() {
    let (subscription, _) = start(40);
    let out = block(subscription, 41, vec![logic::body_of(20, vec![1, 2, 3])]);
    let read = a_read(out);
    broker::reply(plugin, read.request, OK, stamped(&state_json(5, "null"), 41));
    assert_eq!(summary().reserve_text, "0.00000005 ETH");
}

#[test]
fn when_the_subscription_ends_it_says_stale_and_subscribes_again_at_once() {
    let (subscription, _) = start(40);
    broker::reply(plugin, subscription, ERROR, psio::to_pssz(&"reset: the chain switched forks".to_string()));
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    let again = one(out, "subscribe");
    let s = summary();
    assert_eq!((s.sync.as_str(), s.reason.as_str(), s.block), (sync::STALE, "the chain switched forks", 40));
    // The new answer stands whatever its block (here an EARLIER one: another fork).
    let update = host::Update { block: 38, answer: Some(state_json(7, "null").into_bytes()), events: vec![] };
    broker::reply(plugin, again.request, NEXT, psio::to_pssz(&update));
    assert_eq!(events_of(&sent()), ["state_changed", "synced"]);
    let s = summary();
    assert_eq!((s.sync.as_str(), s.block, s.reserve_text.as_str()), (sync::LIVE, 38, "0.00000007 ETH"));
    // A node at its limit of subscribers: answered, not followed. What was read stands.
    broker::reply(plugin, again.request, ERROR, psio::to_pssz(&"no-place: the node sends no events now".to_string()));
    let out = sent();
    assert!(!events_of(&out).contains(&"stale"), "{out:?}");
    one(out, "subscribe");
    assert_eq!(summary().sync, sync::READ);
}

#[test]
fn nobody_signed_in_reads_once_and_a_summary_before_the_answer_waits_for_it() {
    broker::reset();
    ethbridge_client_plugin::forget_for_tests();
    broker::login(plugin, "", "ethbridge", "c0ffee");
    let read = a_read(sent());
    // Asked before the node answered: not answered "nothing yet", and the node is not asked twice.
    broker::request(plugin, VIEW, 7, "summary", psio::to_pssz(&()));
    assert!(sent().is_empty());
    // A host may lack `read` (it is an addition): the plain query is tried, and ITS failure is the failure.
    broker::reply(plugin, read.request, ERROR, psio::to_pssz(&"host: the host has no service `read`".to_string()));
    let query = one(sent(), "query");
    broker::reply(plugin, query.request, ERROR, psio::to_pssz(&"the node is away".to_string()));
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    let waited: api::Summary = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(7)).expect("the summary").body).unwrap();
    assert_eq!((waited.sync.as_str(), waited.reason.as_str()), (sync::STALE, "the node is away"));
    // Read: as of a block, not followed.
    let out = start_guest(40);
    assert_eq!(events_of(&out), ["state_changed", "synced"]);
    assert_eq!(summary().sync, sync::READ);
}

#[test]
fn an_answer_of_an_earlier_block_never_replaces_what_is_held() {
    start(40);
    broker::request(plugin, VIEW, 5, "refresh", psio::to_pssz(&()));
    let read = a_read(sent());
    broker::reply(plugin, read.request, OK, stamped(&state_json(1, "null"), 39));
    let out = sent();
    assert!(!events_of(&out).contains(&"state_changed"), "{out:?}");
    assert_eq!((summary().reserve_text.as_str(), summary().block), ("0.99900000 ETH", 40));
    // One of a later block does (the relay's finality is not in any event: this is how it is learned).
    broker::request(plugin, VIEW, 6, "refresh", psio::to_pssz(&()));
    let read = a_read(sent());
    broker::reply(plugin, read.request, OK, stamped(&state_json(5, "null"), 41));
    assert_eq!(events_of(&sent()), ["state_changed", "synced", "activity_changed"]);
    assert_eq!((summary().reserve_text.as_str(), summary().block, summary().sync.as_str()), ("0.00000005 ETH", 41, sync::LIVE));
}

#[test]
fn the_deposit_is_described_for_the_users_own_wallet_and_nothing_is_sent() {
    start(40);
    let call: api::EthCall = call("deposit_request", psio::to_pssz(&("0.1".to_string(),))).unwrap();
    assert_eq!(call.to, "0x00000000000000000000000000000000000000aa");
    assert_eq!(call.value_wei, "100000000000000000");
    assert_eq!(call.data, format!("0x13765838{:064x}", 49158));
    // No transaction, no query: it is arithmetic on what is held.
    assert!(sent().is_empty());
    let refused: Result<api::EthCall, String> = self::call("deposit_request", psio::to_pssz(&("0.000000001".to_string(),)));
    assert!(refused.unwrap_err().contains("eight decimal places"));
    // Nobody signed in: nobody to credit.
    start_guest(40);
    let refused: Result<api::EthCall, String> = self::call("deposit_request", psio::to_pssz(&("0.1".to_string(),)));
    assert!(refused.unwrap_err().contains("sign in"));
}

#[test]
fn my_withdrawals_are_asked_for_by_owner_a_page_at_a_time() {
    start(40);
    broker::request(plugin, VIEW, 9, "withdrawals", psio::to_pssz(&(true, Page::before(10, "7"))));
    let read = a_read(sent());
    let query = query_of(&read);
    assert!(query.contains(r#"withdrawals(owner: "alice", last: 10, before: "7")"#), "{query}");
    // Never of a block before the one the state is as of (what an event said is in it).
    assert_eq!(read.method, "read_at");
    assert_eq!(psio::from_pssz::<args::read_at>(&read.body).unwrap().at_least, 40);
    let body = r#"{"data":{"withdrawals":{"edges":[
        {"cursor":"3","node":{"id":"3","owner":"alice","address":"aa","amount":"5000000","fee":"1000","created":"10","status":0,"batch":null}}],
        "pageInfo":{"hasNextPage":true,"hasPreviousPage":false,"startCursor":"3","endCursor":"3"}}}}"#;
    broker::reply(plugin, read.request, OK, stamped(body, 44));
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(9)).unwrap();
    let page: Connection<api::Withdrawal> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(page.block, 44, "a page says the block it was read at");
    assert!(page.edges[0].node.can_cancel);
    // Everybody's: no owner in the query.
    broker::request(plugin, VIEW, 10, "withdrawals", psio::to_pssz(&(false, Page::last(5))));
    assert!(query_of(&a_read(sent())).contains("withdrawals(last: 5)"));
    // Mine, signed out: refused without asking the node.
    start_guest(40);
    let refused: Result<Connection<api::Withdrawal>, String> = call("withdrawals", psio::to_pssz(&(true, Page::last(5))));
    assert!(refused.unwrap_err().starts_with("not-signed-in"));
}

/// Answers the read of what the bridge holds for alice.
fn answer_held(units: u64) -> Vec<Envelope> {
    let read = a_read(sent());
    assert!(query_of(&read).contains(r#"heldFor(owner: "alice")"#));
    broker::reply(plugin, read.request, OK, stamped(&format!(r#"{{"data":{{"heldFor":"{units}"}}}}"#), 41));
    sent()
}

#[test]
fn a_withdrawal_takes_what_the_bridge_holds_and_asks_the_wallet_only_for_what_is_missing() {
    let (subscription, _) = start(40);
    let address = "0xAbCDEFabcdefABCDEF0123456789abcdefABCDEF".to_string();
    // Enough is held (amount 0.008 + fee 0.00001): one action of this service, nobody else's.
    broker::request(plugin, VIEW, 11, "withdraw", psio::to_pssz(&(address.clone(), "0.008".to_string())));
    let out = answer_held(999_000);
    let submit = one(out, "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body).unwrap().actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, "withdraw");
    assert_eq!(actions[0].data, psio::to_pssz(&("abcdefabcdefabcdef0123456789abcdefabcdef".to_string(), 800_000u64)));
    broker::reply(plugin, submit.request, OK, psio::to_pssz(&host::Applied { id: "ab".repeat(32), block: Some(Stamp { number: 45, id: String::new() }) }));
    // Live: its effect comes by the bridge's events; nothing is read again.
    let out = sent();
    assert!(out.iter().all(|e| !e.method.starts_with("read")), "{out:?}");
    let receipt: api::Receipt = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(11)).unwrap().body).unwrap();
    assert_eq!(receipt.block, 45);
    assert_eq!(events_of(&block(subscription, 45, vec![state_changed(99_900_000, 801_000, None)])), ["state_changed", "activity_changed", "synced"]);

    // Not enough held (500 of 801000): ONE transaction across two apps: the wallet adds
    // the user's deposit of exactly what is missing into ethbridge.alice.16, then withdraw.
    broker::request(plugin, VIEW, 12, "withdraw", psio::to_pssz(&(address, "0.008".to_string())));
    let out = answer_held(500);
    let open = one(out, "tx_open");
    broker::reply(plugin, open.request, OK, psio::to_pssz(&77u64));
    let wallet = one(sent(), "deposit_into");
    assert_eq!(wallet.to, "tokens2");
    let asked: tokens2_client_api::api::args::deposit_into = psio::from_pssz(&wallet.body).unwrap();
    assert_eq!((asked.tx, asked.token, asked.kind, asked.amount_units.as_str()), (77, 7, 16, "800500"));
    broker::reply(plugin, wallet.request, OK, Vec::new());
    let add = one(sent(), "tx_add");
    let added = psio::from_pssz::<args::tx_add>(&add.body).unwrap();
    assert_eq!((added.handle, added.actions[0].method.as_str()), (77, "withdraw"));
    broker::reply(plugin, add.request, OK, Vec::new());
    let submit = one(sent(), "tx_submit");
    // The user declines the transaction the client showed them: the caller's failure, by its kind.
    broker::reply(plugin, submit.request, ERROR, psio::to_pssz(&"declined: you did not approve it".to_string()));
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(12)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body).unwrap().starts_with("declined"));

    // Refused before anything is asked: an address that is not one, an amount finer than a unit.
    for (address, amount, why) in [("0x12", "0.008", "40 hex digits"), ("0xAbCDEFabcdefABCDEF0123456789abcdefABCDEF", "0.000000001", "eight decimal places")] {
        let refused: Result<api::Receipt, String> = call("withdraw", psio::to_pssz(&(address.to_string(), amount.to_string())));
        assert!(refused.unwrap_err().contains(why));
        assert!(sent().is_empty());
    }
}

#[test]
fn a_command_is_one_transaction_of_this_service() {
    start(40);
    broker::request(plugin, VIEW, 11, "cancel", psio::to_pssz(&("3".to_string(),)));
    let submit = one(sent(), "submit");
    assert_eq!(submit.to, HOST);
    let actions = psio::from_pssz::<args::submit>(&submit.body).unwrap().actions;
    assert_eq!(actions.len(), 1);
    assert_eq!((actions[0].method.as_str(), &actions[0].data), ("cancel", &psio::to_pssz(&(3u64,))));
    broker::reply(plugin, submit.request, OK, psio::to_pssz(&host::Applied { id: "ab".repeat(32), block: Some(Stamp { number: 45, id: String::new() }) }));
    let out = sent();
    let receipt: api::Receipt = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(11)).unwrap().body).unwrap();
    assert_eq!((receipt.block, receipt.text.as_str()), (45, "Withdrawal 3 cancelled: what was locked is held for you again"));

    // gather: the batch's nonce and the signer as the service takes them.
    broker::request(plugin, VIEW, 12, "gather", psio::to_pssz(&("0".to_string(), 2u32)));
    let submit = one(sent(), "submit");
    let actions = psio::from_pssz::<args::submit>(&submit.body).unwrap().actions;
    assert_eq!((actions[0].method.as_str(), &actions[0].data), ("gather", &psio::to_pssz(&(0u64, 2u8))));
    // The chain's refusal is the caller's failure, in the service's words.
    broker::reply(plugin, submit.request, ERROR, psio::to_pssz(&"chain: ETH signature request binding".to_string()));
    let reply = sent().into_iter().find(|e| e.in_reply_to == Some(12)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body).unwrap().contains("ETH signature request binding"));
}

#[test]
fn a_command_and_what_is_held_for_the_user_are_for_this_apps_own_view() {
    start(40);
    // Another app's plugin: no transaction, and not what the bridge holds for the user either.
    for (method, args) in [("make_batch", psio::to_pssz(&())), ("held", psio::to_pssz(&())), ("withdraw", psio::to_pssz(&("0x12".to_string(), "1".to_string())))] {
        broker::request(plugin, "evil", 20, method, args);
        let out = sent();
        assert!(out.iter().all(|e| e.method != "submit" && !e.method.starts_with("read") && e.method != "tx_open"), "{method}: {out:?}");
        assert_eq!(out.iter().find(|e| e.in_reply_to == Some(20)).unwrap().method, ERROR, "{method}");
    }
    // Nobody signed in.
    start_guest(40);
    let refused: Result<api::Receipt, String> = call("make_batch", psio::to_pssz(&()));
    assert!(refused.unwrap_err().starts_with("not-signed-in"));
    assert!(sent().iter().all(|e| e.method != "submit"));
}
