//! Client-side expiration and stops (`plugin.schema`). Nothing of them is
//! in the service. THE PERMISSION IN ADVANCE (LIMIT (ii)) is per record:
//! the person's own choice when they placed; used once. With it the plugin
//! sends ONE cancel at an order's time and ONE take when a stop's price is
//! reached; without it (or withdrawn) it sends nothing and the view asks.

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
    assert_eq!(auto::order_state(None, 100), order::NONE);
    // Before its time: ARMED where the record carries the person's permission, ASK where it does not.
    assert_eq!(auto::order_state(Some(&record(200, true)), 100), order::ARMED);
    assert_eq!(auto::order_state(Some(&record(200, false)), 100), order::ASK);
    // At its time and after: DUE.
    assert_eq!(auto::order_state(Some(&record(200, true)), 200), order::DUE);
    assert_eq!(auto::order_state(Some(&record(200, false)), 999), order::DUE);
    // What is done about it: nothing without the picture; the record goes with the order;
    // a cancel only at the time, only with the record's permission, and ONCE.
    assert_eq!(auto::expiry_due(&record(200, true), 300, None), Due::Wait);
    assert_eq!(auto::expiry_due(&record(200, true), 100, Some(false)), Due::Drop);
    assert_eq!(auto::expiry_due(&record(200, true), 199, Some(true)), Due::Wait);
    assert_eq!(auto::expiry_due(&record(200, true), 200, Some(true)), Due::Cancel);
    assert_eq!(auto::expiry_due(&record(200, false), 200, Some(true)), Due::Wait);
    assert_eq!(auto::expiry_due(&Expiry { sent: 201, ..record(200, true) }, 300, Some(true)), Due::Wait);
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
    assert_eq!(auto::armed_state(true), stop::ARMED);
    assert_eq!(auto::armed_state(false), stop::ASK);
}

fn first(answer: &Value) -> Value {
    answer["orders"][0].clone()
}

/// The orders every `ex.cancel` that left the plugin names: applied, and held by the host.
fn cancels(host: &Host) -> Vec<u64> {
    let held = host.held_submitted();
    host.applied
        .iter()
        .chain(held.iter())
        .flatten()
        .filter_map(|step| match step {
            Step::Ex(method, data) if method == "cancel" => match model_action(method, data).unwrap() {
                Action::Cancel { order } => Some(order),
                other => panic!("{other:?}"),
            },
            _ => None,
        })
        .collect()
}

/// Alice's order with a time, resting: the view of her orders, the order's id, its time.
fn placed(host: &mut Host, auto: bool) -> (Query, u64, u32) {
    let orders = host.open(ORDERS);
    assert_eq!(host.latest(&orders)["autoPermission"], json!(true), "the permission in advance exists");
    let expires = host.chain.time + 60;
    assert_eq!(host.intent("place_limit", resting(Some(expires), auto)).state, state::APPLIED);
    assert_eq!(host.table_len("Unbound"), 1, "the record is written before the transaction is sent");
    host.block();
    let shown = first(&host.latest(&orders));
    assert_eq!((shown["expires"].clone(), shown["auto"].clone()), (json!(expires), json!(if auto { "ARMED" } else { "ASK" })));
    assert_eq!((host.table_len("Expiry"), host.table_len("Unbound")), (1, 0), "bound to the order the service named");
    (orders, shown["id"].as_u64().unwrap(), expires)
}

#[test]
fn at_its_time_exactly_one_cancel_of_that_order_is_sent_with_no_press_and_never_a_second() {
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    // ONE wake-up was asked of the host, for that time.
    assert_eq!(host.slept.len(), 1, "{:?}", host.slept);
    assert!((58_000..=62_000).contains(&host.slept[0]));
    host.reads_taken();
    // Time passes with no block, no page and no press: the wake-up comes.
    host.wait(59_000);
    assert!(host.quiet(&orders), "before its time nothing is said");
    assert_eq!(cancels(&host), Vec::<u64>::new(), "and nothing is sent");
    host.wait(2_000);
    assert_eq!(cancels(&host), vec![id], "ONE cancel, of that order, at the time");
    assert_eq!(host.applied.last().unwrap().len(), 1, "and nothing else in its transaction");
    assert!(host.reads_taken().is_empty(), "what the wake-up wakes reads nothing");
    // Before the chain's event comes, anything may wake the plugin again: it does not send twice.
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.wait(120_000);
    assert_eq!((cancels(&host), host.refused.len()), (vec![id], 0), "no second cancel left the plugin");
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0, "the record goes with the order");
    host.block();
    host.wait(600_000);
    assert_eq!(cancels(&host), vec![id]);
    // THE ONE WAKE-UP IS THE ONLY TIMER: nothing else was ever asked of the host's clock, and nothing was read.
    assert_eq!(host.slept.len(), 1, "{:?}", host.slept);
    assert!(host.reads_taken().is_empty());
}

#[test]
fn the_cancel_is_not_sent_again_when_the_app_starts_again_before_its_answer() {
    let mut host = Host::with_market();
    let (_, id, _) = placed(&mut host, true);
    // The cancel leaves at the time; its answer never comes (the app is closed first).
    host.hold_submit = true;
    host.block_after(61);
    assert_eq!(cancels(&host), vec![id]);
    assert_eq!(host.applied.len(), 1, "only the order itself was applied");
    // The app opens again on this device: the order still rests and its time is past.
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"), "the row asks");
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.block();
    host.wait(600_000);
    assert_eq!(cancels(&host), vec![id], "the permission was used once: this device sends no second cancel");
    // The person's press is an ordinary cancel.
    host.hold_submit = false;
    assert_eq!(host.intent("cancel", psio::to_pssz(&(id,))).state, state::APPLIED);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
}

#[test]
fn another_devices_cancel_arriving_first_is_harmless() {
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    // The time comes on two devices at once. The other device's cancel is in the block first;
    // this device's picture still shows the order.
    host.wait(59_000);
    host.act("alice", Action::Cancel { order: id }).unwrap();
    host.wait(2_000);
    assert_eq!(host.refused, vec!["no order".to_string()], "this device's ONE cancel was refused: no order");
    assert_eq!(host.applied.len(), 1, "nothing else happened");
    // Whatever wakes the plugin before the chain's event comes: the refusal is not an occasion to send again.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(host.refused.len(), 1);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(600_000);
    host.block();
    assert_eq!((host.refused.len(), host.applied.len()), (1, 1), "and nothing was sent after it");
}

#[test]
fn nothing_is_sent_for_a_record_without_the_permission_or_whose_permission_was_withdrawn() {
    // The person placed it WITHOUT the permission.
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, false);
    host.reads_taken();
    host.wait(61_000);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"), "the view is told: Expired: cancel?");
    host.block();
    host.wait(600_000);
    assert_eq!((cancels(&host), host.applied.len()), (Vec::new(), 1), "nothing was sent");
    assert!(host.reads_taken().is_empty(), "what the wake-up wakes reads nothing");
    // The person presses: an ordinary cancel; the order's leaving drops the record.
    assert_eq!(host.intent("cancel", psio::to_pssz(&(id,))).state, state::APPLIED);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);

    // The person placed it WITH the permission and WITHDREW it on the open order.
    let mut host = Host::with_market();
    let (orders, id, expires) = placed(&mut host, true);
    assert_eq!(host.intent("set_expiry", psio::to_pssz(&(id, Some(expires), false))).state, state::APPLIED);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ASK"));
    host.block_after(61);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    host.block();
    host.wait(600_000);
    assert_eq!((cancels(&host), host.applied.len()), (Vec::new(), 1), "withdrawn: nothing was sent");
    // The record is the device's: withdrawn stays withdrawn when the app opens again.
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    host.block();
    assert_eq!(cancels(&host), Vec::<u64>::new());

    // A time already past is refused; a time set later on a resting order carries what the person
    // chose then; null removes it.
    assert_eq!(host.intent("place_limit", resting(Some(host.chain.time - 1), true)).refused.as_deref(), Some(api::EXPIRED));
    assert_eq!(host.intent("set_expiry", psio::to_pssz(&(id, Some(host.chain.time + 500), true))).state, state::APPLIED);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ARMED"));
    assert_eq!(host.intent("set_expiry", psio::to_pssz(&(id, None::<u32>, true))).state, state::APPLIED);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("NONE"));
    assert_eq!(host.table_len("Expiry"), 0);
    host.block_after(600);
    assert_eq!(cancels(&host), Vec::<u64>::new(), "no time: nothing is ever sent");
}

#[test]
fn nothing_is_sent_for_an_order_already_gone_or_without_the_picture_of_the_persons_orders() {
    // The order is gone before its time (the person cancelled it): its record went with it.
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    assert_eq!(host.intent("cancel", psio::to_pssz(&(id,))).state, state::APPLIED);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(61_000);
    host.block();
    assert_eq!((cancels(&host), host.refused.len()), (vec![id], 0), "only the person's own cancel was ever sent");

    // The app was closed over the time and opens where the node gives no picture: nothing is decided.
    let mut host = Host::with_market();
    let (_, id, _) = placed(&mut host, true);
    host.closed_for(600);
    host.refuse_subscriptions = Some("busy".into());
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    host.latest_response(&orders);
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.wait(600_000);
    assert_eq!((cancels(&host), host.refused.len()), (Vec::new(), 0), "no picture of the person's orders: nothing is sent");
    assert_eq!(host.table_len("Expiry"), 1, "and the record is kept");
    // The node answers when the person asks again: the order rests, its time is past: the ONE cancel.
    host.refuse_subscriptions = None;
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    assert_eq!(cancels(&host), vec![id]);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
}

#[test]
fn an_overdue_cancel_is_sent_when_the_app_next_opens_whatever_page_it_opens_on() {
    let mut host = Host::with_market();
    let (_, id, _) = placed(&mut host, true);
    // The app is closed over the order's time; the chain goes on.
    host.closed_for(600);
    assert_eq!(cancels(&host), Vec::<u64>::new());
    // It opens on the list of markets: no view asks for the person's orders, no key is pressed.
    host.sign_in("alice");
    let list = host.open("{ markets { id } }");
    host.latest(&list);
    assert_eq!(cancels(&host), vec![id], "the overdue cancel, ONE, at the opening");
    host.block();
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(600_000);
    host.block();
    assert_eq!(cancels(&host), vec![id]);
    assert!(host.slept.is_empty() || host.slept.iter().all(|ms| *ms > 5_000), "no timer but the one wake-up: {:?}", host.slept);
}

#[test]
fn the_expiration_without_the_permission_survives_the_app_closing_and_asks_when_it_opens() {
    let mut host = Host::with_market();
    let (_, _, expires) = placed(&mut host, false);
    host.closed_for(600);
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    let shown = first(&host.latest(&orders));
    assert_eq!((shown["expires"].clone(), shown["auto"].clone()), (json!(expires), json!("DUE")));
    assert!(host.applied.len() == 1, "only the order itself was ever sent");
}

/// A SELL stop at 1.95 quote atoms a base atom (the pool stands at 2), selling 1,000 (at least 900
/// of them) and no worse than 1.2.
fn stop_input(auto: bool) -> Vec<u8> {
    psio::to_pssz(&(StopInput { market: 1, side: "SELL".into(), trigger: RatioInput { quote: 195, base: 100 }, amount: 1_000, worst_price: RatioInput { quote: 12, base: 10 }, at_least: 900, auto },))
}

fn takes(host: &Host) -> Vec<Action> {
    host.applied
        .iter()
        .flatten()
        .filter_map(|step| match step {
            Step::Ex(method, data) if method == "take" => Some(model_action(method, data).unwrap()),
            _ => None,
        })
        .collect()
}

/// The take a stop of [`stop_input`] sends: exactly what was recorded.
fn recorded() -> Action {
    Action::Take { market: 1, mode: 0, side: 1, amount: 1_000, worst_price: Ratio { quote: 12, base: 10 }, at_least: 900 }
}

#[test]
fn a_stop_without_the_permission_asks_when_it_is_reached_and_sends_nothing() {
    let mut host = Host::with_market();
    let stops = host.open(STOPS);
    host.latest(&stops);
    let receipt = host.intent("place_stop", stop_input(false));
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
    assert_eq!(takes(&host), Vec::new());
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
fn a_stop_sends_exactly_one_take_of_exactly_what_was_recorded_when_the_pool_reaches_it() {
    let mut host = Host::with_market();
    let stops = host.open(STOPS);
    host.latest(&stops);
    host.intent("place_stop", stop_input(true));
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("ARMED"));
    host.reads_taken();
    // A pool change that does not reach it: nothing.
    host.act("bob", take(1, 1, 10_000, 1, 1_000)).unwrap();
    host.block();
    let pool = &host.chain.model.markets[&1];
    assert!(!auto::reached(1, pool.x, pool.y, 195, 100));
    assert_eq!((takes(&host), host.latest(&stops)["stops"][0]["state"].clone()), (Vec::new(), json!("ARMED")));
    // It is reached: ONE take, with no press: the market, side, amount, worst price and at-least of the record.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "{:?}", host.refused);
    assert_eq!(host.applied.last().unwrap().len(), 1, "and nothing else in its transaction");
    let done = host.latest(&stops)["stops"][0].clone();
    assert_eq!(done["state"], json!("DONE"));
    assert!(done["tx"].is_string());
    // The pool goes on moving below the trigger (its own take's event among them): never again.
    host.block();
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "at most once");
    assert!(host.reads_taken().iter().all(|r| !r.contains("market(id: 1)")), "the stop read nothing");
    assert!(host.slept.is_empty(), "a stop has no timer: {:?}", host.slept);
}

#[test]
fn a_stop_is_not_sent_again_when_the_app_starts_again_before_its_answer() {
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    host.hold_submit = true;
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(host.held_submitted().len(), 1, "the ONE take left; its answer never comes");
    host.sign_in("alice");
    let stops = host.open(STOPS);
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("SENT"));
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!((host.held_submitted().len(), takes(&host)), (1, Vec::new()), "a take is not harmless twice: no second");
}

#[test]
fn a_stop_fires_only_on_the_device_that_armed_it_and_is_watched_whatever_page_is_open() {
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    // ANOTHER DEVICE of the person that holds the same record (as the shared bucket will give it):
    // the device's own name is not the arming one's.
    let arming = host.store.clone();
    host.store.tables.remove("Device");
    host.sign_in("alice");
    let stops = host.open(STOPS);
    let shown = host.latest(&stops)["stops"][0].clone();
    assert_eq!((shown["state"].clone(), shown["here"].clone(), shown["watching"].clone()), (json!("ARMED"), json!(false), json!(false)));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), Vec::new(), "another device does not fire it");
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("ARMED"));
    // THE ARMING DEVICE opens the app on the list of markets: no view shows the stop's market, no key is pressed.
    host.store = arming;
    host.sign_in("alice");
    let list = host.open("{ markets { id } }");
    host.latest(&list);
    host.act("bob", take(1, 1, 5_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "the pool's next change reaches it on the arming device: ONE take");
}

#[test]
fn a_stop_does_not_fire_from_a_picture_that_is_not_live() {
    let mut host = Host::with_market();
    let stops = host.open(STOPS);
    host.latest(&stops);
    host.intent("place_stop", stop_input(true));
    // The node stops following: what is held is a snapshot.
    host.end_subscriptions("no-place");
    host.follows = false;
    assert_eq!(host.latest(&stops)["stops"][0]["watching"], json!(false), "the view is told it is not watched");
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // The person refreshes: the snapshot shows a price beyond the trigger, and still nothing is sent:
    // a stop is checked only when a `poolChanged` of a live picture arrives.
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    host.block();
    assert_eq!((takes(&host), host.latest(&stops)["stops"][0]["state"].clone()), (Vec::new(), json!("ARMED")));
}
