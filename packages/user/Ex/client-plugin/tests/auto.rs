//! Client-side expiration and stops (`plugin.schema`). Nothing of them is
//! in the service. THIS BUILD SENDS NOTHING BY ITSELF: at the time the view
//! is told and asks. The paths that would send are tested with the
//! permission handed in.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput, StopInput};
use ex_client_plugin::auto::{self, auto as order, stop, Due, Expiry, StopRec};
use serde_json::{json, Value};

const ORDERS: &str = "{ orders { id remaining expires auto } autoPermission }";
const STOPS: &str = "{ stops { id state here watching tx refused } market(id: 1) { pool { base quote } } }";

fn resting(expires: Option<u32>, auto: bool) -> Vec<u8> {
    psio::to_pssz(&(Order { market: 1, mode: "SPOT".into(), side: "SELL".into(), amount: 40_000, limit: RatioInput { quote: 260, base: 100 }, kind: "STANDARD".into(), expires, auto },))
}

fn record(expires: u32, auto: bool) -> Expiry {
    Expiry { order: 7, market: 1, expires, auto, sent: 0 }
}

#[test]
fn an_orders_expiration_is_none_ask_armed_or_due() {
    assert_eq!(auto::order_state(None, 100, true), order::NONE);
    // Before its time: ARMED only where the person asked for it AND the permission is held.
    assert_eq!(auto::order_state(Some(&record(200, true)), 100, true), order::ARMED);
    assert_eq!(auto::order_state(Some(&record(200, true)), 100, false), order::ASK);
    assert_eq!(auto::order_state(Some(&record(200, false)), 100, true), order::ASK);
    // At its time and after: DUE.
    assert_eq!(auto::order_state(Some(&record(200, true)), 200, true), order::DUE);
    assert_eq!(auto::order_state(Some(&record(200, false)), 999, false), order::DUE);
    // What is done about it: nothing without the picture; the record goes with the order;
    // a cancel only at the time, with the permission, where asked for, and ONCE.
    assert_eq!(auto::expiry_due(&record(200, true), 300, None, true), Due::Wait);
    assert_eq!(auto::expiry_due(&record(200, true), 100, Some(false), true), Due::Drop);
    assert_eq!(auto::expiry_due(&record(200, true), 199, Some(true), true), Due::Wait);
    assert_eq!(auto::expiry_due(&record(200, true), 200, Some(true), true), Due::Cancel);
    assert_eq!(auto::expiry_due(&record(200, true), 200, Some(true), false), Due::Wait);
    assert_eq!(auto::expiry_due(&record(200, false), 200, Some(true), true), Due::Wait);
    assert_eq!(auto::expiry_due(&Expiry { sent: 201, ..record(200, true) }, 300, Some(true), true), Due::Wait);
    // The one wake-up is for the earliest time still ahead.
    assert_eq!(auto::next_wake(&[record(500, false), record(300, true), record(50, true)], 100), Some(300));
    assert_eq!(auto::next_wake(&[record(50, true)], 100), None);
}

fn a_stop(side: u8, state: &str) -> StopRec {
    StopRec { id: "s".into(), market: 1, side, trigger_quote: 3, trigger_base: 2, amount: 10, worst_quote: 1, worst_base: 1, state: state.into(), device: "here".into(), ..StopRec::default() }
}

#[test]
fn a_stop_fires_at_most_once_only_armed_only_on_the_arming_device_only_with_a_live_picture() {
    // The trigger is 3/2. The pool's price is Y/X, compared exactly.
    assert!(auto::reached(1, 2_000, 3_000, 3, 2) && auto::reached(0, 2_000, 3_000, 3, 2), "at the trigger both are reached");
    assert!(auto::reached(1, 2_000, 2_999, 3, 2) && !auto::reached(1, 2_000, 3_001, 3, 2), "a SELL stop: at or below");
    assert!(auto::reached(0, 2_000, 3_001, 3, 2) && !auto::reached(0, 2_000, 2_999, 3, 2), "a BUY stop: at or above");
    assert!(!auto::reached(1, u64::MAX, u64::MAX, 1, 2), "no overflow: the products are taken wide");

    let mut s = a_stop(1, stop::ARMED);
    assert!(!auto::fire(&mut s, "here", true, 2_000, 3_001), "not reached");
    assert!(!auto::fire(&mut s, "another", true, 2_000, 2_000), "another device holds no right to fire it");
    assert!(!auto::fire(&mut s, "here", false, 2_000, 2_000), "a picture that is not live is not acted on");
    assert_eq!(s.state, stop::ARMED);
    assert!(auto::fire(&mut s, "here", true, 2_000, 2_000));
    assert_eq!(s.state, stop::SENT);
    assert!(!auto::fire(&mut s, "here", true, 2_000, 1_000), "it never fires again");
    // A stop the view is to ask about does not fire.
    let mut asking = a_stop(1, stop::ASK);
    assert!(!auto::fire(&mut asking, "here", true, 2_000, 2_000));
    assert_eq!(asking.state, stop::ASK);
    assert!(auto::watching(&asking, "here", true) && !auto::watching(&asking, "another", true) && !auto::watching(&asking, "here", false));
    // The take's result ends it, once.
    auto::sent(&mut s, Ok("abcd".into()), 50);
    assert_eq!((s.state.as_str(), s.tx.as_deref(), s.ended), (stop::DONE, Some("abcd"), 50));
    auto::sent(&mut s, Err("late".into()), 60);
    assert_eq!(s.state, stop::DONE);
    let mut failed = a_stop(0, stop::SENT);
    auto::sent(&mut failed, Err("slippage".into()), 70);
    assert_eq!((failed.state.as_str(), failed.refused.as_deref()), (stop::FAILED, Some("slippage")));
    assert_eq!(auto::armed_state(true, true), stop::ARMED);
    assert_eq!(auto::armed_state(true, false), stop::ASK);
    assert_eq!(auto::armed_state(false, true), stop::ASK);
}

fn first(answer: &Value) -> Value {
    answer["orders"][0].clone()
}

#[test]
fn at_its_time_an_order_is_due_and_this_build_sends_nothing_by_itself() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    assert_eq!(host.latest(&orders)["autoPermission"], json!(false), "sending without a press is held");
    let expires = host.chain.time + 60;
    // The person asks for the cancel to be sent by itself: this build cannot, and says so (ASK).
    assert_eq!(host.intent("place_limit", resting(Some(expires), true)).state, state::APPLIED);
    assert_eq!(host.table_len("Unbound"), 1, "the record is written before the transaction is sent");
    host.block();
    let shown = first(&host.latest(&orders));
    assert_eq!((shown["expires"].clone(), shown["auto"].clone()), (json!(expires), json!("ASK")));
    assert_eq!((host.table_len("Expiry"), host.table_len("Unbound")), (1, 0), "bound to the order the service named");
    // ONE wake-up was asked of the host, for that time.
    let wakes: Vec<u32> = host.slept.iter().copied().filter(|ms| *ms > 5_000).collect();
    assert_eq!(wakes.len(), 1, "{:?}", host.slept);
    assert!((58_000..=62_000).contains(&wakes[0]));
    host.reads_taken();
    let sent = host.applied.len();
    // Time passes with no block and no page: the wake-up comes.
    host.wait(59_000);
    assert!(host.quiet(&orders), "before its time nothing is said");
    host.wait(2_000);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"), "the view is told: Expired: cancel?");
    assert_eq!(host.applied.len(), sent, "nothing was sent");
    assert!(host.reads_taken().is_empty(), "what the wake-up wakes reads nothing");
    // The person presses: the cancel is an ordinary intent; the order's leaving drops the record.
    let id = first(&host.now(ORDERS))["id"].as_u64().unwrap();
    host.answers(&orders);
    assert_eq!(host.intent("cancel", psio::to_pssz(&(id,))).state, state::APPLIED);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    // An expiration that is already past is refused; one set later on a resting order is kept; null removes it.
    assert_eq!(host.intent("place_limit", resting(Some(host.chain.time - 1), false)).refused.as_deref(), Some(api::EXPIRED));
    assert_eq!(host.intent("place_limit", resting(None, false)).state, state::APPLIED);
    host.block();
    let id = first(&host.latest(&orders))["id"].as_u64().unwrap();
    assert_eq!(host.intent("set_expiry", psio::to_pssz(&(id, Some(host.chain.time + 500), false))).state, state::APPLIED);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ASK"));
    assert_eq!(host.intent("set_expiry", psio::to_pssz(&(id, None::<u32>, false))).state, state::APPLIED);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("NONE"));
    assert_eq!(host.table_len("Expiry"), 0);
}

#[test]
fn the_expiration_survives_the_app_closing_and_is_due_when_it_opens() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let expires = host.chain.time + 60;
    host.intent("place_limit", resting(Some(expires), false));
    host.block();
    // The app is closed over its time; it opens: the record is the device's.
    host.block_after(600);
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    let shown = first(&host.latest(&orders));
    assert_eq!((shown["expires"].clone(), shown["auto"].clone()), (json!(expires), json!("DUE")));
    assert!(host.applied.len() == 1, "only the order itself was ever sent");
}

#[test]
fn with_the_permission_the_cancel_is_sent_once_at_the_time() {
    let mut host = Host::with_market();
    auto::grant_for_tests(true);
    let orders = host.open(ORDERS);
    assert_eq!(host.latest(&orders)["autoPermission"], json!(true));
    let expires = host.chain.time + 60;
    host.intent("place_limit", resting(Some(expires), true));
    host.block();
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ARMED"));
    host.reads_taken();
    host.wait(61_000);
    let cancels = |host: &Host| host.applied.iter().flatten().filter(|s| matches!(s, Step::Ex(method, _) if method == "cancel")).count();
    assert_eq!(cancels(&host), 1, "ONE cancel, at the time");
    // Before the chain's event comes, anything may wake the plugin again: it does not send twice.
    assert_eq!(host.view("tick", psio::to_pssz(&())).is_ok(), true);
    host.wait(120_000);
    assert_eq!(cancels(&host), 1);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    assert!(host.reads_taken().is_empty());
}

fn stop_input(auto: bool) -> Vec<u8> {
    // A SELL stop at 1.95 quote atoms a base atom (the pool stands at 2), selling 1,000 for any price.
    psio::to_pssz(&(StopInput { market: 1, side: "SELL".into(), trigger: RatioInput { quote: 195, base: 100 }, amount: 1_000, worst_price: RatioInput { quote: 1, base: 1_000 }, at_least: 0, auto },))
}

fn takes(host: &Host) -> usize {
    host.applied.iter().flatten().filter(|s| matches!(s, Step::Ex(method, _) if method == "take")).count()
}

#[test]
fn a_stop_that_is_reached_asks_and_this_build_sends_nothing() {
    let mut host = Host::with_market();
    let stops = host.open(STOPS);
    host.latest(&stops);
    let receipt = host.intent("place_stop", stop_input(true));
    assert_eq!(receipt.state, state::APPLIED);
    let shown = host.latest(&stops)["stops"][0].clone();
    assert_eq!((shown["state"].clone(), shown["here"].clone(), shown["watching"].clone()), (json!("ASK"), json!(true), json!(true)));
    assert!(host.applied.is_empty(), "nothing of a stop is on the chain");
    // The pool's price falls through the trigger.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    let pool = &host.chain.model.markets[&1];
    assert!(auto::reached(1, pool.x, pool.y, 195, 100), "the trigger is reached");
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("ASK"), "the view asks; the plugin sent nothing");
    assert_eq!(takes(&host), 0);
    // The person cancels it: it is kept as CANCELLED and never acts.
    let id = shown["id"].as_str().unwrap().to_string();
    assert_eq!(host.intent("cancel_stop", psio::to_pssz(&(id.clone(),))).state, state::APPLIED);
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("CANCELLED"));
    assert_eq!(host.intent("cancel_stop", psio::to_pssz(&(id,))).state, state::REFUSED);
    // It is this device's own record: it is there when the app opens again.
    host.sign_in("alice");
    assert_eq!(host.now(STOPS)["stops"][0]["state"], json!("CANCELLED"));
}

#[test]
fn with_the_permission_a_stop_fires_one_take_when_the_pool_event_reaches_it() {
    let mut host = Host::with_market();
    auto::grant_for_tests(true);
    let stops = host.open(STOPS);
    host.latest(&stops);
    host.intent("place_stop", stop_input(true));
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("ARMED"));
    // A pool change that does not reach it: nothing.
    host.act("bob", take(1, 1, 10_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!((takes(&host), host.latest(&stops)["stops"][0]["state"].clone()), (0, json!("ARMED")));
    // It is reached: ONE take, of the stop's amount.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(takes(&host), 1);
    let done = host.latest(&stops)["stops"][0].clone();
    assert_eq!(done["state"], json!("DONE"));
    assert!(done["tx"].is_string());
    let sent = host.applied.last().unwrap();
    assert_eq!(model_action("take", match &sent[0] { Step::Ex(_, data) => data, _ => unreachable!() }).unwrap(), Action::Take { market: 1, mode: 0, side: 1, amount: 1_000, worst_price: Ratio { quote: 1, base: 1_000 }, at_least: 0 });
    // The pool goes on moving below the trigger (its own take's event among them): never again.
    host.block();
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), 1, "at most once");
    assert!(host.reads_taken().iter().all(|r| !r.contains("market(id: 1)")), "the stop read nothing");
}
