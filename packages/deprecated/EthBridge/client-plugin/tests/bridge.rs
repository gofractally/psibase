//! The client plugin without a node and without a host: the broker's
//! messages are delivered by hand (`rt::testing`) and what the plugin sends
//! is read back.

use ethbridge_client_plugin::api::{self, sync};
use ethbridge_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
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
    String::from_utf8(psio::from_pssz::<args::read>(&read.body).unwrap().request.body).unwrap()
}

fn stamped(body: &str, block: u32) -> Vec<u8> {
    psio::to_pssz(&Stamped { body: body.as_bytes().to_vec(), block: Some(Stamp { number: block, id: format!("{block:064x}") }) })
}

/// Signs `user` in and answers the first read at `block`.
fn start(user: &str, block: u32) -> Vec<Envelope> {
    broker::reset();
    broker::login(plugin, user, "ethbridge", "c0ffee");
    let read = one(sent(), "read");
    assert_eq!(read.to, HOST);
    let query = query_of(&read);
    assert!(query.contains("state {"), "{query}");
    assert_eq!(query.contains("accountNumber"), !user.is_empty(), "the account's number is asked for only for somebody: {query}");
    broker::reply(plugin, read.request, OK, stamped(&state_json(99_900_000, "null"), block));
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

#[test]
fn the_state_is_read_once_at_a_block_and_said() {
    let out = start("alice", 40);
    assert_eq!(events_of(&out), ["state_changed", "synced"]);
    let s = summary();
    assert_eq!((s.user.as_str(), s.sync.as_str(), s.block), ("alice", sync::READ, 40));
    assert_eq!(s.reserve_text, "0.99900000 ETH");
    // A summary is answered from what is held: nothing is asked of the node.
    assert!(sent().is_empty());
}

#[test]
fn a_summary_before_the_first_answer_waits_for_it_and_a_failed_read_says_stale() {
    broker::reset();
    broker::login(plugin, "", "ethbridge", "c0ffee");
    let read = one(sent(), "read");
    // Asked before the node answered: not answered "nothing yet", and the node is not asked twice.
    broker::request(plugin, VIEW, 7, "summary", psio::to_pssz(&()));
    assert!(sent().is_empty());
    broker::reply(plugin, read.request, ERROR, psio::to_pssz(&"the node is away".to_string()));
    let out = sent();
    assert_eq!(events_of(&out), ["stale"]);
    let waited: api::Summary = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(7)).expect("the summary").body).unwrap();
    assert_eq!(waited.sync, sync::STALE);
    let s = summary();
    assert_eq!((s.sync.as_str(), s.reason.as_str()), (sync::STALE, "the node is away"));
}

#[test]
fn an_answer_of_an_earlier_block_never_replaces_what_is_held() {
    start("alice", 40);
    // The view asks to read again; the answer is of block 39 (it was on its way).
    broker::request(plugin, VIEW, 5, "refresh", psio::to_pssz(&()));
    let read = one(sent(), "read");
    broker::reply(plugin, read.request, OK, stamped(&state_json(1, "null"), 39));
    let out = sent();
    assert!(!events_of(&out).contains(&"state_changed"), "{out:?}");
    assert_eq!(summary().reserve_text, "0.99900000 ETH");
    assert_eq!(summary().block, 40);
    // One of a later block does.
    broker::request(plugin, VIEW, 6, "refresh", psio::to_pssz(&()));
    let read = one(sent(), "read");
    broker::reply(plugin, read.request, OK, stamped(&state_json(5, "null"), 41));
    assert_eq!(events_of(&sent()), ["state_changed", "synced", "activity_changed"]);
    assert_eq!((summary().reserve_text.as_str(), summary().block), ("0.00000005 ETH", 41));
}

#[test]
fn the_deposit_is_described_for_the_users_own_wallet_and_nothing_is_sent() {
    start("alice", 40);
    let call: api::EthCall = call("deposit_request", psio::to_pssz(&("0.1".to_string(),))).unwrap();
    assert_eq!(call.to, "0x00000000000000000000000000000000000000aa");
    assert_eq!(call.value_wei, "100000000000000000");
    assert_eq!(call.data, format!("0x13765838{:064x}", 49158));
    // No transaction, no query: it is arithmetic on what is held.
    assert!(sent().is_empty());
    let refused: Result<api::EthCall, String> = self::call("deposit_request", psio::to_pssz(&("0.000000001".to_string(),)));
    assert!(refused.unwrap_err().contains("eight decimal places"));
    // Nobody signed in: nobody to credit.
    start("", 40);
    let refused: Result<api::EthCall, String> = self::call("deposit_request", psio::to_pssz(&("0.1".to_string(),)));
    assert!(refused.unwrap_err().contains("sign in"));
}

#[test]
fn my_withdrawals_are_asked_for_by_owner_a_page_at_a_time() {
    start("alice", 40);
    broker::request(plugin, VIEW, 9, "withdrawals", psio::to_pssz(&(true, Page::before(10, "7"))));
    let read = one(sent(), "read");
    let query = query_of(&read);
    assert!(query.contains(r#"withdrawals(owner: "alice", last: 10, before: "7")"#), "{query}");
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
    assert!(query_of(&one(sent(), "read")).contains("withdrawals(last: 5)"));
    // Mine, signed out: refused without asking the node.
    start("", 40);
    let refused: Result<Connection<api::Withdrawal>, String> = call("withdrawals", psio::to_pssz(&(true, Page::last(5))));
    assert!(refused.unwrap_err().starts_with("not-signed-in"));
}

#[test]
fn a_command_is_one_transaction_of_this_service_and_then_one_read() {
    start("alice", 40);
    broker::request(plugin, VIEW, 11, "cancel", psio::to_pssz(&("3".to_string(),)));
    let submit = one(sent(), "submit");
    assert_eq!(submit.to, HOST);
    let actions = psio::from_pssz::<args::submit>(&submit.body).unwrap().actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, "cancel");
    assert_eq!(actions[0].data, psio::to_pssz(&(3u64,)));
    broker::reply(plugin, submit.request, OK, psio::to_pssz(&host::Applied { id: "ab".repeat(32), block: Some(Stamp { number: 45, id: String::new() }), answers: None }));
    // What it changed only the service can say: the state is read again, once.
    let out = sent();
    assert!(out.iter().all(|e| e.in_reply_to != Some(11)), "the receipt waits for the read");
    let read = one(out, "read");
    broker::reply(plugin, read.request, OK, stamped(&state_json(99_900_000, "null"), 45));
    let out = sent();
    assert_eq!(events_of(&out), ["synced", "activity_changed"]);
    let receipt: api::Receipt = psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(11)).unwrap().body).unwrap();
    assert_eq!((receipt.block, receipt.text.as_str()), (45, "Withdrawal 3 cancelled"));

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
fn a_command_is_for_this_apps_own_view_and_a_signed_in_user() {
    start("alice", 40);
    // Another app's plugin.
    broker::request(plugin, "evil", 20, "make_batch", psio::to_pssz(&()));
    let out = sent();
    assert!(out.iter().all(|e| e.method != "submit"), "{out:?}");
    assert_eq!(out.iter().find(|e| e.in_reply_to == Some(20)).unwrap().method, ERROR);
    // Nobody signed in.
    start("", 40);
    let refused: Result<api::Receipt, String> = call("make_batch", psio::to_pssz(&()));
    assert!(refused.unwrap_err().starts_with("not-signed-in"));
    assert!(sent().iter().all(|e| e.method != "submit"));
}
