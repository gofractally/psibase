//! Client-side expiration and stops (`plugin.schema`). Nothing of them is
//! in the service. THE PERMISSION IN ADVANCE (LIMIT (ii)) is per record:
//! the person's own choice when they placed; used once. With it the plugin
//! sends ONE cancel at an order's time and ONE take when a stop's price is
//! reached; without it (or withdrawn) it sends nothing and the view asks.
//! AND THE PERSON'S SWITCH (the host's "Background transactions") decides
//! for every record of the device at the moment each is reached: while it
//! is off nothing is sent by itself and every row asks (the last section).
//! The played host has it ON where a test says nothing.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput, StopInput};
use ex_client_plugin::auto::{self, auto as order, stop, By, Due, Expiry, Heard, StopRec};
use serde_json::{json, Value};

const ORDERS: &str = "{ orders { id remaining expires auto } autoPermission }";
const STOPS: &str =
    "{ stops { id state here watching tx refused } market(id: 1) { pool { base quote } } }";

fn resting(expires: Option<u32>, auto: bool) -> Vec<u8> {
    psio::to_pssz(&(Order {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 40_000,
        limit: RatioInput {
            quote: 260,
            base: 100,
        },
        kind: "STANDARD".into(),
        expires,
        auto,
    },))
}

fn record(expires: u32, auto: bool) -> Expiry {
    Expiry {
        order: 7,
        market: 1,
        expires,
        auto,
        sent: 0,
        sends: None,
    }
}

#[test]
fn an_orders_expiration_is_none_ask_armed_or_due() {
    assert_eq!(auto::order_state(None, 100, true), order::NONE);
    // Before its time: ARMED where the record carries the person's permission, ASK where it does not.
    assert_eq!(
        auto::order_state(Some(&record(200, true)), 100, true),
        order::ARMED
    );
    assert_eq!(
        auto::order_state(Some(&record(200, false)), 100, true),
        order::ASK
    );
    // THE PERSON'S SWITCH IS OFF: the same record asks, whatever it carries.
    assert_eq!(
        auto::order_state(Some(&record(200, true)), 100, false),
        order::ASK
    );
    // At its time and after: DUE.
    assert_eq!(
        auto::order_state(Some(&record(200, true)), 200, true),
        order::DUE
    );
    assert_eq!(
        auto::order_state(Some(&record(200, false)), 999, true),
        order::DUE
    );
    // What is done about it: nothing without the picture; the record goes with the order;
    // a cancel only at the time, only with the record's permission, and ONCE.
    assert_eq!(
        auto::expiry_due(&record(200, true), 300, None, true),
        Due::Wait
    );
    assert_eq!(
        auto::expiry_due(&record(200, true), 100, Some(false), true),
        Due::Drop
    );
    assert_eq!(
        auto::expiry_due(&record(200, true), 199, Some(true), true),
        Due::Wait
    );
    assert_eq!(
        auto::expiry_due(&record(200, true), 200, Some(true), true),
        Due::Cancel
    );
    assert_eq!(
        auto::expiry_due(&record(200, false), 200, Some(true), true),
        Due::Wait
    );
    // AND ONLY WHILE THE PERSON'S SWITCH IS ON AT THAT MOMENT: off, nothing is sent (the row asks); the
    // record of an order that is gone is dropped all the same.
    assert_eq!(
        auto::expiry_due(&record(200, true), 200, Some(true), false),
        Due::Wait
    );
    assert_eq!(
        auto::expiry_due(&record(200, true), 200, Some(false), false),
        Due::Drop
    );
    assert_eq!(
        auto::expiry_due(
            &Expiry {
                sent: 201,
                ..record(200, true)
            },
            300,
            Some(true),
            true
        ),
        Due::Wait
    );
    // The one wake-up is for the earliest time still ahead.
    assert_eq!(
        auto::next_wake(
            &[record(500, false), record(300, true), record(50, true)],
            100
        ),
        Some(300)
    );
    assert_eq!(auto::next_wake(&[record(50, true)], 100), None);
}

fn a_stop(side: u8, state: &str) -> StopRec {
    StopRec {
        id: "s".into(),
        market: 1,
        side,
        trigger_quote: 3,
        trigger_base: 2,
        amount: 10,
        worst_quote: 1,
        worst_base: 1,
        state: state.into(),
        device: "here".into(),
        ..StopRec::default()
    }
}

#[test]
fn a_stop_fires_at_most_once_only_armed_only_on_the_arming_device_only_with_a_live_picture() {
    // The trigger is 3/2. The pool's price is Y/X, compared exactly.
    assert!(
        auto::reached(1, 2_000, 3_000, 3, 2) && auto::reached(0, 2_000, 3_000, 3, 2),
        "at the trigger both are reached"
    );
    assert!(
        auto::reached(1, 2_000, 2_999, 3, 2) && !auto::reached(1, 2_000, 3_001, 3, 2),
        "a SELL stop: at or below"
    );
    assert!(
        auto::reached(0, 2_000, 3_001, 3, 2) && !auto::reached(0, 2_000, 2_999, 3, 2),
        "a BUY stop: at or above"
    );
    assert!(
        !auto::reached(1, u64::MAX, u64::MAX, 1, 2),
        "no overflow: the products are taken wide"
    );

    // WHAT A CHANGE OF THE POOL REACHES: an armed stop's price, on the arming device, with a live picture.
    let mut s = a_stop(1, stop::ARMED);
    assert!(
        !auto::reached_armed(&s, "here", true, 2_000, 3_001),
        "not reached"
    );
    assert!(
        !auto::reached_armed(&s, "another", true, 2_000, 2_000),
        "another device holds no right to fire it"
    );
    assert!(
        !auto::reached_armed(&s, "here", false, 2_000, 2_000),
        "a picture that is not live is not acted on"
    );
    assert!(auto::reached_armed(&s, "here", true, 2_000, 2_000));
    // REACHED, IT FIRES ONLY WHILE THE PERSON'S SWITCH IS ON AT THAT MOMENT, and only on its own device.
    // Off: the record is not changed (it is armed again when the switch is on again).
    assert!(
        !auto::fire(&mut s, "here", false),
        "the switch is off: nothing is sent"
    );
    assert!(
        !auto::fire(&mut s, "another", true),
        "another device holds no right to fire it"
    );
    assert_eq!(s.state, stop::ARMED);
    assert!(auto::fire(&mut s, "here", true));
    assert_eq!(s.state, stop::SENT);
    assert!(
        !auto::reached_armed(&s, "here", true, 2_000, 1_000) && !auto::fire(&mut s, "here", true),
        "it never fires again"
    );
    // A stop the view is to ask about does not fire.
    let mut asking = a_stop(1, stop::ASK);
    assert!(
        !auto::reached_armed(&asking, "here", true, 2_000, 2_000)
            && !auto::fire(&mut asking, "here", true)
    );
    assert_eq!(asking.state, stop::ASK);
    assert!(
        auto::watching(&asking, "here", true)
            && !auto::watching(&asking, "another", true)
            && !auto::watching(&asking, "here", false)
    );
    // The take's answer that says done ends it, once.
    auto::heard(&mut s, Heard::Done("abcd".into()), By::Itself, 50);
    assert_eq!(
        (s.state.as_str(), s.tx.as_deref(), s.ended),
        (stop::DONE, Some("abcd"), 50)
    );
    auto::heard(&mut s, Heard::Refused("late".into()), By::Itself, 60);
    assert_eq!(s.state, stop::DONE);
    let mut failed = a_stop(0, stop::SENT);
    auto::heard(
        &mut failed,
        Heard::Refused("slippage".into()),
        By::Itself,
        70,
    );
    assert_eq!(
        (failed.state.as_str(), failed.refused.as_deref()),
        (stop::FAILED, Some("slippage"))
    );
    assert_eq!(auto::armed_state(true), stop::ARMED);
    assert_eq!(auto::armed_state(false), stop::ASK);
}

#[test]
fn while_the_switch_is_off_an_armed_stop_of_this_device_is_said_as_one_that_asks() {
    let armed = a_stop(1, stop::ARMED);
    // On: said as it is recorded. Off: said as one that asks (the record is not changed by saying it).
    assert_eq!(auto::said_state(&armed, "here", true), stop::ARMED);
    assert_eq!(auto::said_state(&armed, "here", false), stop::ASK);
    // Another device's stop goes by that device's switch, which this one does not know: as recorded.
    assert_eq!(auto::said_state(&armed, "another", false), stop::ARMED);
    // Every other state is said as recorded, whatever the switch.
    for state in [
        stop::ASK,
        stop::SENT,
        stop::DONE,
        stop::FAILED,
        stop::CANCELLED,
        stop::DISMISSED,
    ] {
        for on in [true, false] {
            assert_eq!(auto::said_state(&a_stop(1, state), "here", on), state);
        }
    }
}

#[test]
fn a_press_is_taken_on_a_stop_the_view_was_told_asks_an_armed_one_too_while_the_switch_is_off() {
    // An armed one while the switch is off; not while it is on (it goes by itself); never on another device.
    let mut s = a_stop(1, stop::ARMED);
    assert_eq!(
        auto::press(&mut s, "here", true),
        None,
        "armed with the switch on: no press sends it"
    );
    assert_eq!(
        auto::press(&mut s, "another", false),
        None,
        "another device's stop"
    );
    assert_eq!(s.state, stop::ARMED);
    assert_eq!(
        auto::press(&mut s, "here", false),
        Some(By::Press { armed: true }),
        "and it is said that the record was armed"
    );
    assert_eq!(s.state, stop::SENT);
    assert_eq!(
        auto::press(&mut s, "here", false),
        None,
        "a sent stop is not sent again"
    );
    // A record that asks is pressed whatever the switch.
    for on in [true, false] {
        let mut asking = a_stop(1, stop::ASK);
        assert_eq!(
            auto::press(&mut asking, "here", on),
            Some(By::Press { armed: false })
        );
        assert_eq!(asking.state, stop::SENT);
    }
}

#[test]
fn a_cancel_ends_a_waiting_stop_on_its_own_device_and_no_other_stop() {
    // (the record's state, the device the cancel comes from: is it taken?)
    for (state, device, taken) in [
        (stop::ARMED, "here", true),
        (stop::ASK, "here", true),
        (stop::ARMED, "another", false),
        (stop::ASK, "another", false),
        (stop::SENT, "here", false),
        (stop::DONE, "here", false),
    ] {
        let mut s = a_stop(1, state);
        let became = (auto::cancel(&mut s, device, 77), s.state.clone(), s.ended);
        let wanted = if taken {
            (true, stop::CANCELLED.to_string(), 77)
        } else {
            (false, state.to_string(), 0)
        };
        assert_eq!(
            became, wanted,
            "a stop that is {state}, cancelled from {device}"
        );
    }
}

/// The person's press on `stop` while their switch is off, counted as every send is: who sent it.
fn pressed(stop: &mut StopRec) -> By {
    let by = auto::press(stop, "here", false).expect("a stop that asks");
    auto::sending(stop);
    by
}

#[test]
fn a_pressed_stop_whose_take_did_not_do_it_waits_again_as_its_record_was_with_the_press_counted() {
    // AN ARMED RECORD, PRESSED WHILE THE SWITCH WAS OFF, ONLY COLLECTED: it waits again, armed, the press
    // counted among its sends, and the record says for how many it collected.
    let mut s = a_stop(1, stop::ARMED);
    let by = pressed(&mut s);
    assert!(
        !auto::heard(&mut s, Heard::Collected(2), by, 10),
        "a press is one send: nothing is sent again at once"
    );
    assert_eq!(
        (s.state.as_str(), s.sends, s.collected),
        (stop::ARMED, Some(1), Some(2))
    );
    // THE SWITCH IS ON AND ITS PRICE IS REACHED AGAIN: it goes by itself, and the count carries over: two
    // more, three in all, and then it asks.
    assert!(auto::fire(&mut s, "here", true));
    auto::sending(&mut s);
    assert!(
        auto::heard(&mut s, Heard::Collected(2), By::Itself, 11),
        "the second send of three: sent again at once"
    );
    auto::sending(&mut s);
    assert!(
        !auto::heard(&mut s, Heard::Collected(2), By::Itself, 12),
        "the third: no fourth by itself"
    );
    assert_eq!((s.state.as_str(), s.sends), (stop::ASK, Some(3)));

    // A PRESS THE CHAIN REFUSED: it waits again, armed (the person has the refusal), and it is counted.
    let mut s = a_stop(1, stop::ARMED);
    let by = pressed(&mut s);
    auto::heard(&mut s, Heard::Refused("slippage".into()), by, 10);
    assert_eq!(
        (s.state.as_str(), s.sends, s.refused.clone(), s.ended),
        (stop::ARMED, Some(1), None, 0)
    );
    // A PRESS OF WHICH NOTHING LEFT THIS DEVICE (not sent; the person said no after all): armed, not counted.
    for said in [Heard::NotSent, Heard::Declined] {
        let by = pressed(&mut s);
        auto::heard(&mut s, said, by, 10);
        assert_eq!((s.state.as_str(), s.sends), (stop::ARMED, Some(1)));
    }
    // THE SENDS IN ALL BOUND IT, PRESSES AMONG THEM: after the third that did not do it, it asks.
    let by = pressed(&mut s);
    auto::heard(&mut s, Heard::Collected(1), by, 10);
    assert_eq!((s.state.as_str(), s.sends), (stop::ARMED, Some(2)));
    let by = pressed(&mut s);
    auto::heard(&mut s, Heard::Refused("slippage".into()), by, 10);
    assert_eq!((s.state.as_str(), s.sends), (stop::ASK, Some(3)));

    // A RECORD THAT ASKS, pressed: it asks again, whatever was sent: a press arms nothing.
    let mut asking = a_stop(1, stop::ASK);
    let by = auto::press(&mut asking, "here", true).unwrap();
    auto::sending(&mut asking);
    auto::heard(&mut asking, Heard::Collected(1), by, 10);
    assert_eq!(
        (asking.state.as_str(), asking.sends, asking.collected),
        (stop::ASK, Some(1), Some(1))
    );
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
            Step::Ex(method, data) if method == "cancel" => {
                match model_action(method, data).unwrap() {
                    Action::Cancel { order } => Some(order),
                    other => panic!("{other:?}"),
                }
            }
            _ => None,
        })
        .collect()
}

/// Alice's order with a time a minute ahead, resting: the view of her orders, the order's id, its time.
fn placed(host: &mut Host, auto: bool) -> (Query, u64, u32) {
    placed_for(host, auto, 60)
}

fn placed_for(host: &mut Host, auto: bool, seconds: u32) -> (Query, u64, u32) {
    let orders = host.open(ORDERS);
    // (The person's switch, as the host says it: on where a test says nothing.)
    let on = host.background == Some(true);
    assert_eq!(
        host.latest(&orders)["autoPermission"],
        json!(on),
        "the person's switch, as the host says it"
    );
    let expires = host.chain.time + seconds;
    assert_eq!(
        host.intent("place_limit", resting(Some(expires), auto))
            .state,
        state::APPLIED
    );
    assert_eq!(
        host.table_len("Unbound"),
        1,
        "the record is written before the transaction is sent"
    );
    host.block();
    let shown = first(&host.latest(&orders));
    assert_eq!(
        (shown["expires"].clone(), shown["auto"].clone()),
        (
            json!(expires),
            json!(if auto && on { "ARMED" } else { "ASK" })
        )
    );
    assert_eq!(
        (host.table_len("Expiry"), host.table_len("Unbound")),
        (1, 0),
        "bound to the order the service named"
    );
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
    host.wait(58_000);
    assert!(host.quiet(&orders), "before its time nothing is said");
    assert_eq!(cancels(&host), Vec::<u64>::new(), "and nothing is sent");
    host.wait(3_000);
    assert_eq!(
        cancels(&host),
        vec![id],
        "ONE cancel, of that order, at the time"
    );
    assert_eq!(
        host.applied.last().unwrap().len(),
        1,
        "and nothing else in its transaction"
    );
    // Nobody's call accounts for it: it left under the permission, said to the host in words the person is shown.
    assert_eq!(
        (host.under.clone(), host.unsent.len()),
        (vec![format!("cancel order {id} at the time you set")], 0)
    );
    assert!(
        host.reads_taken().is_empty(),
        "what the wake-up wakes reads nothing"
    );
    // Before the chain's event comes, anything may wake the plugin again: it does not send twice.
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.wait(120_000);
    assert_eq!(
        (cancels(&host), host.refused.len()),
        (vec![id], 0),
        "no second cancel left the plugin"
    );
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(
        host.table_len("Expiry"),
        0,
        "the record goes with the order"
    );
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
    assert_eq!(
        first(&host.latest(&orders))["auto"],
        json!("DUE"),
        "the row asks"
    );
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.block();
    host.wait(600_000);
    assert_eq!(
        cancels(&host),
        vec![id],
        "the permission was used once: this device sends no second cancel"
    );
    // The person's press is an ordinary cancel.
    host.hold_submit = false;
    assert_eq!(
        host.intent("cancel", psio::to_pssz(&(id,))).state,
        state::APPLIED
    );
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
    host.wait(58_000);
    host.act("alice", Action::Cancel { order: id }).unwrap();
    host.wait(3_000);
    assert_eq!(
        host.refused,
        vec!["no order".to_string()],
        "this device's ONE cancel was refused: no order"
    );
    assert_eq!(host.applied.len(), 1, "nothing else happened");
    // Whatever wakes the plugin before the chain's event comes: the refusal is not an occasion to send again.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(host.refused.len(), 1);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(600_000);
    host.block();
    assert_eq!(
        (host.refused.len(), host.applied.len()),
        (1, 1),
        "and nothing was sent after it"
    );
}

#[test]
fn nothing_is_sent_for_a_record_without_the_permission_or_whose_permission_was_withdrawn() {
    // The person placed it WITHOUT the permission.
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, false);
    host.reads_taken();
    host.wait(61_000);
    assert_eq!(
        first(&host.latest(&orders))["auto"],
        json!("DUE"),
        "the view is told: Expired: cancel?"
    );
    host.block();
    host.wait(600_000);
    assert_eq!(
        (cancels(&host), host.applied.len()),
        (Vec::new(), 1),
        "nothing was sent"
    );
    assert!(
        host.reads_taken().is_empty(),
        "what the wake-up wakes reads nothing"
    );
    // The person presses: an ordinary cancel; the order's leaving drops the record.
    assert_eq!(
        host.intent("cancel", psio::to_pssz(&(id,))).state,
        state::APPLIED
    );
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);

    // The person placed it WITH the permission and WITHDREW it on the open order.
    let mut host = Host::with_market();
    let (orders, id, expires) = placed(&mut host, true);
    assert_eq!(
        host.intent("set_expiry", psio::to_pssz(&(id, Some(expires), false)))
            .state,
        state::APPLIED
    );
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ASK"));
    host.block_after(61);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    host.block();
    host.wait(600_000);
    assert_eq!(
        (cancels(&host), host.applied.len()),
        (Vec::new(), 1),
        "withdrawn: nothing was sent"
    );
    // The record is the device's: withdrawn stays withdrawn when the app opens again.
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    host.block();
    assert_eq!(cancels(&host), Vec::<u64>::new());

    // A time already past is refused; a time set later on a resting order carries what the person
    // chose then; null removes it.
    assert_eq!(
        host.intent("place_limit", resting(Some(host.chain.time - 1), true))
            .refused
            .as_deref(),
        Some(api::EXPIRED)
    );
    assert_eq!(
        host.intent(
            "set_expiry",
            psio::to_pssz(&(id, Some(host.chain.time + 500), true))
        )
        .state,
        state::APPLIED
    );
    assert_eq!(first(&host.latest(&orders))["auto"], json!("ARMED"));
    assert_eq!(
        host.intent("set_expiry", psio::to_pssz(&(id, None::<u32>, true)))
            .state,
        state::APPLIED
    );
    assert_eq!(first(&host.latest(&orders))["auto"], json!("NONE"));
    assert_eq!(host.table_len("Expiry"), 0);
    host.block_after(600);
    assert_eq!(
        cancels(&host),
        Vec::<u64>::new(),
        "no time: nothing is ever sent"
    );
}

#[test]
fn nothing_is_sent_for_an_order_already_gone_or_without_the_picture_of_the_persons_orders() {
    // The order is gone before its time (the person cancelled it): its record went with it.
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    assert_eq!(
        host.intent("cancel", psio::to_pssz(&(id,))).state,
        state::APPLIED
    );
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(61_000);
    host.block();
    assert_eq!(
        (cancels(&host), host.refused.len()),
        (vec![id], 0),
        "only the person's own cancel was ever sent"
    );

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
    assert_eq!(
        (cancels(&host), host.refused.len()),
        (Vec::new(), 0),
        "no picture of the person's orders: nothing is sent"
    );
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
    assert_eq!(
        cancels(&host),
        vec![id],
        "the overdue cancel, ONE, at the opening"
    );
    host.block();
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(600_000);
    host.block();
    assert_eq!(cancels(&host), vec![id]);
    assert!(
        host.slept.is_empty() || host.slept.iter().all(|ms| *ms > 5_000),
        "no timer but the one wake-up: {:?}",
        host.slept
    );
}

#[test]
fn the_expiration_without_the_permission_survives_the_app_closing_and_asks_when_it_opens() {
    let mut host = Host::with_market();
    let (_, _, expires) = placed(&mut host, false);
    host.closed_for(600);
    host.sign_in("alice");
    let orders = host.open(ORDERS);
    let shown = first(&host.latest(&orders));
    assert_eq!(
        (shown["expires"].clone(), shown["auto"].clone()),
        (json!(expires), json!("DUE"))
    );
    assert!(
        host.applied.len() == 1,
        "only the order itself was ever sent"
    );
}

/// A SELL stop at 1.95 quote atoms a base atom (the pool stands at 2), selling 1,000 (at least 900
/// of them) and no worse than 1.2.
fn stop_input(auto: bool) -> Vec<u8> {
    psio::to_pssz(&(StopInput {
        market: 1,
        side: "SELL".into(),
        trigger: RatioInput {
            quote: 195,
            base: 100,
        },
        amount: 1_000,
        worst_price: RatioInput {
            quote: 12,
            base: 10,
        },
        at_least: 900,
        auto,
    },))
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
    Action::Take {
        market: 1,
        mode: 0,
        side: 1,
        amount: 1_000,
        worst_price: Ratio {
            quote: 12,
            base: 10,
        },
        at_least: 900,
    }
}

#[test]
fn a_stop_without_the_permission_asks_when_it_is_reached_and_sends_nothing() {
    let mut host = Host::with_market();
    let stops = host.open(STOPS);
    host.latest(&stops);
    let receipt = host.intent("place_stop", stop_input(false));
    assert_eq!(receipt.state, state::APPLIED);
    let shown = host.latest(&stops)["stops"][0].clone();
    assert_eq!(
        (
            shown["state"].clone(),
            shown["here"].clone(),
            shown["watching"].clone()
        ),
        (json!("ASK"), json!(true), json!(true))
    );
    assert!(host.applied.is_empty(), "nothing of a stop is on the chain");
    // The pool's price falls through the trigger.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    let pool = &host.chain.model.markets[&1];
    assert!(
        auto::reached(1, pool.x, pool.y, 195, 100),
        "the trigger is reached"
    );
    assert_eq!(
        host.latest(&stops)["stops"][0]["state"],
        json!("ASK"),
        "the view asks; the plugin sent nothing"
    );
    assert_eq!(takes(&host), Vec::new());
    // The person cancels it: it is kept as CANCELLED and never acts.
    let id = shown["id"].as_str().unwrap().to_string();
    assert_eq!(
        host.intent("cancel_stop", psio::to_pssz(&(id.clone(),)))
            .state,
        state::APPLIED
    );
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("CANCELLED"));
    assert_eq!(
        host.intent("cancel_stop", psio::to_pssz(&(id,))).state,
        state::REFUSED
    );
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
    assert_eq!(
        (
            takes(&host),
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (Vec::new(), json!("ARMED"))
    );
    // It is reached: ONE take, with no press: the market, side, amount, worst price and at-least of the record.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "{:?}", host.refused);
    assert_eq!(
        host.applied.last().unwrap().len(),
        1,
        "and nothing else in its transaction"
    );
    assert_eq!(
        (host.under.clone(), host.unsent.len()),
        (
            vec!["your stop: sell when the price is reached".to_string()],
            0
        )
    );
    let done = host.latest(&stops)["stops"][0].clone();
    assert_eq!(done["state"], json!("DONE"));
    assert!(done["tx"].is_string());
    // The pool goes on moving below the trigger (its own take's event among them): never again.
    host.block();
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "at most once");
    assert!(
        host.reads_taken()
            .iter()
            .all(|r| !r.contains("market(id: 1)")),
        "the stop read nothing"
    );
    assert!(
        host.slept.is_empty(),
        "a stop has no timer: {:?}",
        host.slept
    );
}

#[test]
fn a_stop_is_not_sent_again_when_the_app_starts_again_before_its_answer() {
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    host.hold_submit = true;
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(
        host.held_submitted().len(),
        1,
        "the ONE take left; its answer never comes"
    );
    host.sign_in("alice");
    let stops = host.open(STOPS);
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("SENT"));
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        (host.held_submitted().len(), takes(&host)),
        (1, Vec::new()),
        "a take is not harmless twice: no second"
    );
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
    assert_eq!(
        (
            shown["state"].clone(),
            shown["here"].clone(),
            shown["watching"].clone()
        ),
        (json!("ARMED"), json!(false), json!(false))
    );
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
    assert_eq!(
        takes(&host),
        vec![recorded()],
        "the pool's next change reaches it on the arming device: ONE take"
    );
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
    assert_eq!(
        host.latest(&stops)["stops"][0]["watching"],
        json!(false),
        "the view is told it is not watched"
    );
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // The person refreshes: the snapshot shows a price beyond the trigger, and still nothing is sent:
    // a stop is checked only when a `poolChanged` of a live picture arrives.
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    host.block();
    assert_eq!(
        (
            takes(&host),
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (Vec::new(), json!("ARMED"))
    );
}

// ------------------------------------------------ the host's own gate
//
// The played host keeps the real hosts' rule for a transaction no view's call accounts for (`Gate`): one
// sent under a permission is signed while the person's switch is on; and a host that can tell nobody of it
// (`Gate::Browser`: the app open at its own address only) sends none, whatever the switch.

#[test]
fn what_the_host_did_not_send_leaves_the_permission_unused_and_the_pages_own_call_sends_the_one_cancel(
) {
    let mut host = Host::with_market();
    host.gate = Gate::Browser;
    let (orders, id, _) = placed(&mut host, true);
    // The plugin's own wake-up at the time: the host sends nothing a plugin starts.
    host.wait(61_000);
    assert_eq!(
        (host.unsent.len(), cancels(&host)),
        (1, Vec::new()),
        "asked once; nothing left the device"
    );
    assert_eq!(first(&host.latest(&orders))["auto"], json!("DUE"));
    // The person's picture goes on changing (an order from another device of theirs): the host is not asked again
    // of the plugin's own accord.
    host.act("alice", limit(1, 1, 1_000, 300, 100)).unwrap();
    host.block();
    host.block();
    host.wait(600_000);
    assert_eq!(
        (host.unsent.len(), cancels(&host)),
        (1, Vec::new()),
        "not asked again without a view's call"
    );
    // THE PAGE'S OWN CALL (its wake-up at the time, its seeing the row due): the ONE cancel, with no press.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(
        cancels(&host),
        vec![id],
        "what never left the device did not use the permission"
    );
    assert_eq!(
        host.under,
        vec![format!("cancel order {id} at the time you set"); 2]
    );
    // And never a second.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.block();
    let left: Vec<u64> = host.latest(&orders)["orders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    assert!(!left.contains(&id) && left.len() == 1, "{left:?}");
    assert_eq!(host.table_len("Expiry"), 0);
    host.wait(600_000);
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(
        (cancels(&host), host.refused.len(), host.unsent.len()),
        (vec![id], 0, 1)
    );
}

/// Met on a node: at the order's time the plugin's own wake-up and the page's call arrive together. The
/// page's call looked while the plugin's own attempt was out (to be refused by a host that sends nothing a
/// plugin starts), found the cancel "sent", did nothing; and nothing called again. The order stayed.
#[test]
fn the_pages_call_that_arrives_while_the_plugins_own_attempt_is_out_waits_for_it_and_sends_the_one_cancel(
) {
    let mut host = Host::with_market();
    host.gate = Gate::Browser;
    let (orders, id, _) = placed(&mut host, true);
    // The host's answer to what the plugin starts by itself is on its way.
    host.hold = vec!["submit_under"];
    host.wait(61_000);
    assert_eq!(
        (host.held_out(), host.unsent.len(), cancels(&host)),
        (1, 1, Vec::new()),
        "the plugin's own attempt is out"
    );
    // THE PAGE'S CALL, meanwhile: not answered before the attempt is.
    let tick = host.send("ex", VIEW, "tick", psio::to_pssz(&()));
    assert!(
        !host.replies.contains_key(&tick) && cancels(&host).is_empty(),
        "the page's call waits for the attempt's answer"
    );
    // The host refuses the plugin's own attempt: the page's call sends the ONE cancel, and is answered.
    host.answer_held();
    assert_eq!(
        cancels(&host),
        vec![id],
        "the cancel left in the page's call"
    );
    assert_eq!(
        host.replies.get(&tick).map(|reply| reply.method.as_str()),
        Some(psibase_client_plugin::envelope::OK)
    );
    host.block();
    assert!(
        host.latest(&orders)["orders"]
            .as_array()
            .unwrap()
            .is_empty(),
        "the order is gone"
    );
    // And never a second.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!((cancels(&host), host.refused.len()), (vec![id], 0));
}

/// HOWEVER THE PLUGIN'S OWN ATTEMPT ENDS, the page's call that waited for it is woken. Here the device takes no
/// write when the attempt records that the permission is used: the attempt ends in that failure (nothing has
/// left the device), nothing else says that anything changed, and the page's call must not be left waiting
/// for a sending that is over.
#[test]
fn the_pages_call_that_waited_is_answered_when_the_plugins_own_attempt_ends_in_a_failure() {
    let mut host = Host::with_market();
    let (_orders, id, _) = placed(&mut host, true);
    // The device takes no write, and its answer is on its way.
    host.fail_writes = true;
    host.hold = vec!["table_apply"];
    host.wait(61_000);
    assert_eq!(
        (host.held_out(), cancels(&host)),
        (1, Vec::new()),
        "the plugin's own attempt is out: its use of the permission is being written"
    );
    // THE PAGE'S CALL, meanwhile: it waits for the attempt.
    let tick = host.send("ex", VIEW, "tick", psio::to_pssz(&()));
    assert!(
        !host.replies.contains_key(&tick),
        "the page's call waits for the attempt"
    );
    // The write fails: the attempt is over. The page's call is answered (and no cancel has left twice).
    host.fail_writes = false;
    host.answer_held();
    assert_eq!(
        host.replies.get(&tick).map(|reply| reply.method.as_str()),
        Some(psibase_client_plugin::envelope::OK),
        "the page's call was left waiting for a sending that is over"
    );
    assert!(
        cancels(&host).iter().all(|order| *order == id) && cancels(&host).len() <= 1,
        "{:?}",
        cancels(&host)
    );
}

#[test]
fn an_overdue_cancel_the_host_did_not_send_at_the_opening_is_sent_in_the_pages_call_once() {
    let mut host = Host::with_market();
    host.gate = Gate::Browser;
    let (_, id, _) = placed(&mut host, true);
    host.closed_for(600);
    // The app opens: the page's first call comes before the picture of the person's orders is held. (The
    // device's records are read at the host's word of who is signed in, and the picture is asked for then:
    // here the node has no place for it yet, and the host holds the asking.)
    host.follows = false;
    host.sign_in("alice");
    assert_eq!(
        host.held_subscriptions(),
        1,
        "the picture of the person's orders is asked for, and not there yet"
    );
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    // The node has a place: the picture arrives, and with it the plugin's own try.
    host.place();
    let orders = host.open(ORDERS);
    assert_eq!(
        first(&host.latest(&orders))["auto"],
        json!("DUE"),
        "the page sees the row due"
    );
    assert_eq!(
        (host.unsent.len(), cancels(&host)),
        (1, Vec::new()),
        "the plugin's own try at the opening was not sent"
    );
    // The page calls once on seeing it.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(cancels(&host), vec![id]);
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
}

#[test]
fn a_stop_reached_where_the_host_sends_nothing_a_plugin_starts_asks_and_no_take_leaves() {
    let mut host = Host::with_market();
    host.gate = Gate::Browser;
    let stops = host.open(STOPS);
    host.latest(&stops);
    host.intent("place_stop", stop_input(true));
    assert_eq!(host.latest(&stops)["stops"][0]["state"], json!("ARMED"));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // Nothing left the device: the stop is reached and the row asks. It did not fail, and it is not lost.
    let shown = host.latest(&stops)["stops"][0].clone();
    assert_eq!(
        (
            shown["state"].clone(),
            shown["refused"].clone(),
            shown["tx"].clone()
        ),
        (json!("ASK"), Value::Null, Value::Null)
    );
    assert_eq!(
        (host.unsent.len(), takes(&host), host.held_submitted().len()),
        (1, Vec::new(), 0)
    );
    // The pool goes on moving below the trigger: a stop that asks is not sent by the plugin.
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!((host.unsent.len(), takes(&host)), (1, Vec::new()));
    // It is the device's record: it asks when the app opens again.
    host.sign_in("alice");
    assert_eq!(host.now(STOPS)["stops"][0]["state"], json!("ASK"));
}

#[test]
fn a_time_set_anew_is_a_new_record_whatever_became_of_the_old_ones_sending() {
    let mut host = Host::with_market();
    host.gate = Gate::Browser;
    let (_, id, _) = placed(&mut host, true);
    host.wait(61_000);
    assert_eq!((host.unsent.len(), cancels(&host)), (1, Vec::new()));
    // The person gives the order a new time, with the permission.
    assert_eq!(
        host.intent(
            "set_expiry",
            psio::to_pssz(&(id, Some(host.chain.time + 400), true))
        )
        .state,
        state::APPLIED
    );
    // Where the host signs what is under a permission, the new record's ONE cancel leaves at its time with no view's call.
    host.gate = Gate::Terminal;
    host.wait(400_000);
    assert_eq!((cancels(&host), host.unsent.len()), (vec![id], 1));
}

// ------------------------------------------------ the host's longest sleep
//
// Both real hosts answer a sleep after a minute at the most (`LONGEST_SLEEP_MS`, the played host's too).

#[test]
fn a_time_beyond_the_hosts_longest_sleep_is_waited_for_one_sleep_at_a_time_that_reads_nothing() {
    let mut host = Host::with_market();
    let (orders, id, expires) = placed_for(&mut host, true, 3_600);
    host.reads_taken();
    let switch_asked = host.switch_asked;
    let mut asked = host.slept.len();
    assert_eq!((asked, host.sleepers.len()), (1, 1));
    // Minute by minute (a block each) up to the last minute: each answer finds the time not come.
    let now = || (psibase_client_plugin::now_ms() / 1000) as u32;
    let mut minutes = 0;
    while expires - now() > 61 {
        host.block_after(60);
        minutes += 1;
        if minutes == 5 {
            // The person's picture changes meanwhile (an order from another device of theirs): what is due is
            // looked at again, and no second sleep is asked for the same time.
            host.act("alice", limit(1, 1, 1_000, 300, 100)).unwrap();
            host.block();
        }
        assert_eq!(host.sleepers.len(), 1, "ONE sleep is pending at any time");
        assert!(
            host.slept.len() <= asked + 1,
            "and one was asked for the minute that passed, at the most: {:?}",
            &host.slept[asked..]
        );
        asked = host.slept.len();
    }
    host.block_after(expires - now() - 1);
    assert_eq!(
        cancels(&host),
        Vec::<u64>::new(),
        "nothing is sent before the time"
    );
    assert!(host.reads_taken().is_empty(), "and nothing is read");
    // (Not by a minute's end, not by a change of the picture: only where something would be sent.)
    assert_eq!(
        host.switch_asked, switch_asked,
        "nor is the host asked for the person's switch meanwhile"
    );
    assert!(
        (59..=61).contains(&host.slept.len()),
        "an hour of the host's minutes: {}",
        host.slept.len()
    );
    // The time: the ONE cancel, and no sleep after it.
    host.block_after(2);
    assert_eq!(cancels(&host), vec![id]);
    host.block();
    assert_eq!(
        host.latest(&orders)["orders"].as_array().map(Vec::len),
        Some(1),
        "the other order rests on"
    );
    let asked = host.slept.len();
    host.block_after(600);
    host.block();
    assert_eq!(
        (host.slept.len(), host.sleepers.len(), cancels(&host)),
        (asked, 0, vec![id]),
        "nothing is waited for when no time is ahead"
    );
    assert!(host.reads_taken().is_empty());
}

// WHAT THE PLUGIN DOES ITSELF, with nothing sent to the chain, IS DONE WHEN IT SAYS APPLIED: its receipt says
// so (`outcome` DONE) with no answer of the chain to read, and a view words it as done, never as "submitted".

/// An order's time, set on this device.
#[test]
fn an_expiry_set_on_this_device_is_done_with_no_answer_read() {
    let mut host = Host::with_market();
    let (_, id, expires) = placed(&mut host, true);
    let receipt = host.intent("set_expiry", psio::to_pssz(&(id, Some(expires), false)));
    assert_eq!(
        (receipt.state.as_str(), receipt.outcome.as_deref()),
        (state::APPLIED, Some(api::outcome::DONE)),
        "{receipt:?}"
    );
}

/// A stop, kept on this device.
#[test]
fn a_stop_placed_on_this_device_is_done_with_no_answer_read() {
    let mut host = Host::with_market();
    let receipt = host.intent("place_stop", stop_input(false));
    assert_eq!(
        (receipt.state.as_str(), receipt.outcome.as_deref()),
        (state::APPLIED, Some(api::outcome::DONE)),
        "{receipt:?}"
    );
}

/// A stop of this device, cancelled.
#[test]
fn a_stop_cancelled_on_this_device_is_done_with_no_answer_read() {
    let mut host = Host::with_market();
    let id = host.intent("place_stop", stop_input(false)).id.unwrap();
    let receipt = host.intent("cancel_stop", psio::to_pssz(&(id,)));
    assert_eq!(
        (receipt.state.as_str(), receipt.outcome.as_deref()),
        (state::APPLIED, Some(api::outcome::DONE)),
        "{receipt:?}"
    );
}

// ------------------------------------------------ what a send of the plugin's own did
//
// IN A BLOCK IS NOT DONE. What became of a take or a cancel that the plugin sent is read from the action's
// own answer, as the host hands it (`Applied.answers`). A COLLECTION ONLY is not done: by itself the plugin
// sends the same action again, at once, `AUTO_SENDS_MOST` sends in all at the most; then the view asks.
// (Built on the first option of the question put on it, 25 Dec.) NO ANSWER, or one that cannot be read:
// nothing is said of done, and nothing is sent again.
//
// The plays are the model's own, on the played exchange, each as far as the step its vector says is a
// collection only: `cover-collect-for-payment` (dave's sale of 10,000) and `collect-for-a-cancel` (cyd's
// cancel of his ask).

const SENT_STOPS: &str = "{ stops { id state tx refused collected unread unknown } }";

fn a_collection_only(step: &Value) -> bool {
    step["expect"]["result"]["collected"].is_number()
}

/// Dave, before the sale the play says is a collection only for ONE: with one hand-over an action, EVERY
/// send of it is one (its payment needs about fifteen).
fn a_sale_that_collects() -> Host {
    Host::played("cover-collect-for-payment", a_collection_only, "dave")
}

/// Dave, before the sale the play says is a collection only for TWELVE (twelve hand-overs an action): SENT
/// AGAIN, IT GOES.
fn a_sale_that_goes_when_sent_again() -> Host {
    let twelve = |step: &Value| step["expect"]["result"]["collected"] == json!(12);
    Host::played("cover-collect-for-payment", twelve, "dave")
}

/// Dave's stop for that sale (10,000 at any price), which any price of the pool reaches.
fn sale_stop(auto: bool) -> Vec<u8> {
    psio::to_pssz(&(StopInput {
        market: 1,
        side: "SELL".into(),
        trigger: RatioInput {
            quote: u64::MAX,
            base: 1,
        },
        amount: 10_000,
        worst_price: RatioInput {
            quote: 1,
            base: u64::MAX,
        },
        at_least: 0,
        auto,
    },))
}

fn sale() -> Action {
    Action::Take {
        market: 1,
        mode: 0,
        side: 1,
        amount: 10_000,
        worst_price: Ratio {
            quote: 1,
            base: u64::MAX,
        },
        at_least: 0,
    }
}

/// The pool of market 1 changes (alice adds to it), in a block: every armed stop of it is looked at.
fn the_pool_changes(host: &mut Host) {
    let adding = Action::EnterPool {
        market: 1,
        base: 1_000,
        quote: 150_000,
        at_least: 0,
    };
    host.act("alice", adding).unwrap();
    host.block();
}

/// The one stop, and the one expiration, as THE DEVICE holds it.
fn stop_on_device(host: &Host) -> StopRec {
    let rows = &host.store.tables["StopRec"];
    assert_eq!(rows.len(), 1);
    psio::from_pssz(rows.values().next().unwrap()).unwrap()
}
fn expiry_on_device(host: &Host) -> Expiry {
    let rows = &host.store.tables["Expiry"];
    assert_eq!(rows.len(), 1);
    psio::from_pssz(rows.values().next().unwrap()).unwrap()
}

fn shown_stop(host: &mut Host) -> Value {
    host.now(SENT_STOPS)["stops"][0].clone()
}

#[test]
fn a_stops_take_that_was_only_a_collection_is_not_done_and_is_sent_again_at_once_until_it_is() {
    let mut host = a_sale_that_goes_when_sent_again();
    host.intent("place_stop", sale_stop(true));
    the_pool_changes(&mut host);
    // The first take was accepted as a collection only: nothing was sold. THE SAME TAKE left again in the
    // same flow, with no press and no timer, and that one was done: the stop is DONE by it.
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            host.slept.len(),
            shown_stop(&mut host)["state"].clone()
        ),
        (vec![sale(); 2], 2, 0, json!("DONE")),
        "{:?}",
        host.refused
    );
}

#[test]
fn a_stop_sends_its_take_three_times_in_all_at_the_most_and_then_asks_saying_what_was_collected() {
    let mut host = a_sale_that_collects();
    host.intent("place_stop", sale_stop(true));
    the_pool_changes(&mut host);
    assert_eq!(
        takes(&host),
        vec![sale(); 3],
        "each a collection only: three sends in all, and no fourth: {:?}",
        host.refused
    );
    // REACHED, AND THE VIEW ASKS: never done, no transaction to show, and for how many it last collected.
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            shown["state"].clone(),
            shown["collected"].clone(),
            shown["tx"].clone(),
            shown["refused"].clone()
        ),
        (json!("ASK"), json!(1), Value::Null, Value::Null)
    );
    // It asks: nothing more leaves by itself, whatever the pool does, and the device says so when the app
    // opens again.
    the_pool_changes(&mut host);
    host.sign_in("dave");
    the_pool_changes(&mut host);
    let again = shown_stop(&mut host);
    assert_eq!(
        (
            takes(&host).len(),
            again["state"].clone(),
            again["collected"].clone()
        ),
        (3, json!("ASK"), json!(1))
    );
}

#[test]
fn a_stops_send_is_counted_on_the_device_before_it_leaves() {
    let mut host = a_sale_that_collects();
    host.intent("place_stop", sale_stop(true));
    // The take leaves, and its answer never comes.
    host.hold_submit = true;
    the_pool_changes(&mut host);
    let record = stop_on_device(&host);
    assert_eq!(
        (
            host.held_submitted().len(),
            record.state.as_str(),
            record.sends
        ),
        (1, stop::SENT, Some(1)),
        "whatever becomes of the take or of the app, the device says it was sent, once"
    );
}

#[test]
fn a_stops_take_whose_answer_was_not_handed_is_sent_and_is_neither_done_nor_sent_again() {
    let mut host = Host::with_market();
    host.hands = Hands::Nothing;
    host.intent("place_stop", stop_input(true));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // In a block, and what its take did is not known: SENT with its transaction. Nothing is said of done.
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            shown["state"].clone(),
            shown["tx"].is_string(),
            shown["unread"].clone()
        ),
        (json!("SENT"), true, json!(false))
    );
    // And it is not sent again by itself, whatever the pool does.
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "one take, and no second");
}

#[test]
fn a_stops_take_whose_answer_cannot_be_read_is_sent_and_the_view_is_told_so() {
    let mut host = Host::with_market();
    host.hands = Hands::Unreadable;
    host.intent("place_stop", stop_input(true));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            shown["state"].clone(),
            shown["tx"].is_string(),
            shown["unread"].clone(),
            takes(&host)
        ),
        (json!("SENT"), true, json!(true), vec![recorded()])
    );
}

// ------------------------------------------------ the person's press on a stop that asks
//
// ONE code path with what the plugin sends by itself: the intent `send_stop` sends the take the record
// says, once, and the record becomes what the take's own answer says. The view keeps no book of it.

/// Alice's stop of [`stop_input`], WITHOUT the permission, reached: it asks. Its id.
fn a_stop_that_asks(host: &mut Host) -> String {
    let id = host.intent("place_stop", stop_input(false)).id.unwrap();
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    id
}

fn press(host: &mut Host, id: &str) -> api::Receipt {
    host.intent("send_stop", psio::to_pssz(&(id.to_string(),)))
}

#[test]
fn a_press_on_a_stop_that_asks_sends_its_take_once_and_the_stop_is_done_by_the_takes_own_answer() {
    let mut host = Host::with_market();
    let id = a_stop_that_asks(&mut host);
    let receipt = press(&mut host, &id);
    // The person's own transaction (under no permission given before): ONE take of what the record says.
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.outcome.as_deref(),
            takes(&host),
            host.under.len(),
            shown["state"].clone(),
            shown["tx"].clone()
        ),
        (
            state::APPLIED,
            Some(api::outcome::DONE),
            vec![recorded()],
            0,
            json!("DONE"),
            json!(receipt.id)
        )
    );
    // A stop that does not ask is not sent by a press: a take is not harmless twice.
    let second = press(&mut host, &id);
    assert_eq!(
        (second.refused.as_deref(), takes(&host).len()),
        (Some("no stop"), 1)
    );
}

#[test]
fn a_pressed_stop_that_only_collected_still_asks_with_the_count_and_the_same_press_sends_it_again()
{
    let mut host = a_sale_that_goes_when_sent_again();
    let id = host.intent("place_stop", sale_stop(false)).id.unwrap();
    // COLLECTED, NOT DONE: the receipt says so, and the stop is NOT ended: it asks, with the count.
    let first = press(&mut host, &id);
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            first.state.as_str(),
            first.collected,
            shown["state"].clone(),
            shown["collected"].clone()
        ),
        (state::COLLECTED, Some(12), json!("ASK"), json!(12))
    );
    // The same press again: the take goes, and the stop is done by it.
    let second = press(&mut host, &id);
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            second.outcome.as_deref(),
            takes(&host),
            shown["state"].clone(),
            shown["collected"].clone()
        ),
        (
            Some(api::outcome::DONE),
            vec![sale(); 2],
            json!("DONE"),
            Value::Null
        )
    );
}

#[test]
fn a_pressed_stop_whose_takes_answer_was_not_handed_is_sent_and_never_ended_on_applied_alone() {
    let mut host = Host::with_market();
    host.hands = Hands::Nothing;
    let id = a_stop_that_asks(&mut host);
    let receipt = press(&mut host, &id);
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.outcome.as_deref(),
            shown["state"].clone(),
            shown["tx"].clone()
        ),
        (state::APPLIED, None, json!("SENT"), json!(receipt.id)),
        "applied says nothing of done: the stop is sent, with its transaction, and not done or cancelled"
    );
}

#[test]
fn a_pressed_stop_the_chain_refuses_still_asks_and_the_person_has_the_refusal() {
    let mut host = Host::with_market();
    // (A stop whose take cannot be had: at least more than the pool holds.)
    let input = StopInput {
        market: 1,
        side: "SELL".into(),
        trigger: RatioInput {
            quote: 195,
            base: 100,
        },
        amount: 1_000,
        worst_price: RatioInput {
            quote: 12,
            base: 10,
        },
        at_least: u64::MAX,
        auto: false,
    };
    let id = host
        .intent("place_stop", psio::to_pssz(&(input,)))
        .id
        .unwrap();
    let receipt = press(&mut host, &id);
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.refused.is_some(),
            shown["state"].clone(),
            shown["refused"].clone()
        ),
        (state::REFUSED, true, json!("ASK"), Value::Null)
    );
}

/// A press the HOST failed (here: the account that pays has no fuel left; the chain took nothing): the stop
/// asks as before, and the person's receipt is the host's failure as it came, its kind before its text, as
/// every other press's is (tests/intents.rs).
#[test]
fn a_pressed_stop_the_host_failed_still_asks_and_the_person_has_the_failure_with_its_kind() {
    const NO_FUEL: &str = "out-of-fuel: alice has no fuel";
    let mut host = Host::with_market();
    let id = a_stop_that_asks(&mut host);
    host.fail_submit = Some(NO_FUEL.into());
    let receipt = press(&mut host, &id);
    assert_eq!(receipt, api::Receipt::refused(NO_FUEL));
    assert_eq!(shown_stop(&mut host)["state"], json!("ASK"));
}

// ------------------------------------------------ a sent stop whose result is not known
//
// ONE RULE: A SENT STOP WHOSE TAKE IS NOT OUT NOW IS ONE WHOSE RESULT IS NOT KNOWN (`Stop.unknown`): its take
// is in a block and no answer said what it did; or no reply came to it (a press, or what the plugin sent by
// itself); or the app closed while it was out. Nothing sends it again, no press and no timer. THE PERSON
// PUTS IT AWAY (`dismiss_stop`): it ends as what it is, DISMISSED (sent, result not known), never DONE and
// never CANCELLED, and its record leaves the device thirty days after, as every ended stop's does.

fn dismiss(host: &mut Host, id: &str) -> api::Receipt {
    host.intent("dismiss_stop", psio::to_pssz(&(id.to_string(),)))
}

#[test]
fn a_press_no_reply_came_to_leaves_the_stop_sent_with_its_result_not_known_and_no_press_sends_it_again(
) {
    let mut host = Host::with_market();
    let id = a_stop_that_asks(&mut host);
    // The take left, the chain took it, AND NO REPLY CAME (the host's unknown-outcome kind).
    host.no_reply = Some(true);
    let first = press(&mut host, &id);
    host.no_reply = None;
    let shown = shown_stop(&mut host);
    // The person has the host's words as the receipt, with their kind. The stop is NOT put back to asking: a
    // second press is refused, and ONE take is on the chain.
    let second = press(&mut host, &id);
    assert_eq!(
        first.refused.as_deref(),
        Some("unknown-outcome: the connection ended")
    );
    assert_eq!(
        (
            first.state.as_str(),
            shown["state"].clone(),
            shown["tx"].clone(),
            shown["unknown"].clone(),
            stop_on_device(&host).state,
            second.refused.as_deref(),
            takes(&host).len()
        ),
        (
            state::REFUSED,
            json!("SENT"),
            Value::Null,
            json!(true),
            stop::SENT.to_string(),
            Some("no stop"),
            1
        )
    );
}

#[test]
fn a_take_the_plugin_sent_by_itself_that_no_reply_came_to_is_not_failed_it_is_sent_with_its_result_not_known(
) {
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    // The pool reaches it, the ONE take leaves under the permission, the chain takes it, AND NO REPLY COMES.
    host.no_reply = Some(true);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            shown["state"].clone(),
            shown["tx"].clone(),
            shown["refused"].clone(),
            shown["unknown"].clone(),
            stop_on_device(&host).state
        ),
        (
            json!("SENT"),
            Value::Null,
            Value::Null,
            json!(true),
            stop::SENT.to_string()
        ),
        "it may have been sold: never said as failed"
    );
}

#[test]
fn a_take_the_plugin_sent_by_itself_that_no_reply_came_to_is_never_sent_again() {
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    host.no_reply = Some(true);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // Whatever the pool does after, and when the app opens again: ONE take left this device.
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.sign_in("alice");
    host.now(SENT_STOPS);
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        (
            host.under.len(),
            takes(&host).len(),
            stop_on_device(&host).sends
        ),
        (1, 1, Some(1))
    );
}

#[test]
fn a_sent_stop_whose_result_is_not_known_is_put_away_by_the_person_and_ends_as_neither_done_nor_cancelled(
) {
    let mut host = Host::with_market();
    host.hands = Hands::Nothing;
    host.intent("place_stop", stop_input(true));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // In a block, and no answer said what its take did: the view is told the result is not known.
    let shown = shown_stop(&mut host);
    let (id, tx) = (
        shown["id"].as_str().unwrap().to_string(),
        shown["tx"].clone(),
    );
    assert_eq!(
        (
            shown["state"].clone(),
            tx.is_string(),
            shown["unknown"].clone()
        ),
        (json!("SENT"), true, json!(true))
    );
    // PUT AWAY: no transaction; the record ends as what it is, and keeps its transaction.
    let before = host.applied.len();
    let receipt = dismiss(&mut host, &id);
    let kept = stop_on_device(&host);
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.outcome.as_deref(),
            kept.state.as_str(),
            json!(kept.tx),
            host.applied.len() - before
        ),
        (
            state::APPLIED,
            Some(api::outcome::DONE),
            stop::DISMISSED,
            tx,
            0
        )
    );
    // It is put away once.
    assert_eq!(dismiss(&mut host, &id).refused.as_deref(), Some("no stop"));
    // THIRTY DAYS AFTER, its record leaves the device as every ended stop's does (where a stop is next
    // placed).
    host.block_after(auto::STOP_KEPT_S + 1);
    host.intent("place_stop", stop_input(false));
    let left: Vec<String> = host.store.tables["StopRec"]
        .values()
        .map(|row| psio::from_pssz::<StopRec>(row).unwrap().state)
        .collect();
    assert_eq!(
        left,
        vec![stop::ASK.to_string()],
        "the stop that was put away is gone; the new one is there"
    );
}

#[test]
fn a_stop_whose_take_is_out_now_is_not_yet_one_whose_result_is_not_known_and_is_not_put_away() {
    let mut host = Host::with_market();
    let id = host.intent("place_stop", stop_input(true)).id.unwrap();
    host.hold_submit = true;
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // The ONE take is out: its answer is still to come. (A press on it meanwhile is refused, and takes
    // nothing of that.)
    let pressed = press(&mut host, &id);
    let shown = shown_stop(&mut host);
    assert_eq!(
        (
            host.held_submitted().len(),
            pressed.refused.as_deref(),
            shown["state"].clone(),
            shown["unknown"].clone()
        ),
        (1, Some("no stop"), json!("SENT"), json!(false))
    );
    // Nothing puts it away meanwhile: the answer comes, and the stop is what it says.
    let refused = dismiss(&mut host, &id);
    host.release();
    assert_eq!(
        (
            refused.refused.as_deref(),
            shown_stop(&mut host)["state"].clone(),
            takes(&host)
        ),
        (Some("no stop"), json!("DONE"), vec![recorded()])
    );
}

#[test]
fn a_stop_whose_take_was_out_when_the_app_closed_is_one_whose_result_is_not_known_and_is_put_away()
{
    let mut host = Host::with_market();
    host.intent("place_stop", stop_input(true));
    host.hold_submit = true;
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // The app closes with the take out, and opens again: no answer of it will ever come here.
    host.sign_in("alice");
    let shown = shown_stop(&mut host);
    let id = shown["id"].as_str().unwrap().to_string();
    let receipt = dismiss(&mut host, &id);
    assert_eq!(
        (
            shown["state"].clone(),
            shown["tx"].clone(),
            shown["unknown"].clone(),
            receipt.outcome.as_deref(),
            stop_on_device(&host).state
        ),
        (
            json!("SENT"),
            Value::Null,
            json!(true),
            Some(api::outcome::DONE),
            stop::DISMISSED.to_string()
        )
    );
}

#[test]
fn only_a_sent_stop_is_put_away() {
    let mut host = Host::with_market();
    // One that waits with the permission; the same one, done; one that asks.
    let armed = host.intent("place_stop", stop_input(true)).id.unwrap();
    let waiting = dismiss(&mut host, &armed).refused;
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    let done = dismiss(&mut host, &armed).refused;
    let asks = host.intent("place_stop", stop_input(false)).id.unwrap();
    let asking = dismiss(&mut host, &asks).refused;
    let mut states: Vec<String> = host.now(SENT_STOPS)["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["state"].as_str().unwrap().to_string())
        .collect();
    states.sort();
    let no = Some("no stop".to_string());
    assert_eq!(
        (waiting, done, asking, states),
        (
            no.clone(),
            no.clone(),
            no,
            vec!["ASK".to_string(), "DONE".to_string()]
        )
    );
}

// ONLY THE STOP'S OWN DEVICE SENDS ITS TAKE AND SAYS WHAT BECAME OF IT. A record read on another device of the
// person's (as the shared bucket will give it) may be one whose take is out on the device that sent it: "not
// out here" says nothing there. So the other device sends nothing for it at a press, does not say its result
// is not known, and does not put it away: that would write over a record its own device is about to end.

/// The person's other device, holding the same records: the device's own name is not the one they carry.
fn on_another_device(host: &mut Host) {
    host.store.tables.remove("Device");
    host.sign_in("alice");
}

#[test]
fn on_another_device_a_sent_stop_is_not_one_whose_result_is_not_known_and_is_not_put_away_there() {
    let mut host = Host::with_market();
    let id = a_stop_that_asks(&mut host);
    // Pressed on its own device, the take left AND NO REPLY CAME: there, its result is not known.
    host.no_reply = Some(true);
    press(&mut host, &id);
    host.no_reply = None;
    on_another_device(&mut host);
    let shown = host.now("{ stops { state here unknown } }")["stops"][0].clone();
    assert_eq!(
        (
            shown["state"].clone(),
            shown["here"].clone(),
            shown["unknown"].clone()
        ),
        (json!("SENT"), json!(false), json!(false)),
        "its take may be out on the device that sent it"
    );
    let receipt = dismiss(&mut host, &id);
    assert_eq!(
        (receipt.refused.as_deref(), stop_on_device(&host).state),
        (Some("no stop"), stop::SENT.to_string()),
        "the record of the device that sent it is not written over"
    );
}

#[test]
fn a_stop_that_asks_is_not_sent_by_a_press_on_another_device() {
    let mut host = Host::with_market();
    let id = a_stop_that_asks(&mut host);
    on_another_device(&mut host);
    let receipt = press(&mut host, &id);
    assert_eq!(
        (
            receipt.refused.as_deref(),
            takes(&host).len(),
            stop_on_device(&host).state
        ),
        (Some("no stop"), 0, stop::ASK.to_string()),
        "no take leaves the other device, and the record still asks on its own"
    );
}

// A CANCEL IS TAKEN ON THE STOP'S OWN DEVICE ONLY, as the press and the put-away are. The device that placed a
// waiting stop holds it in memory and reads its records once, when the app opens: CANCELLED written to the
// record from another device would not keep that device from sending the stop's take, and the person would
// have been told "Stop cancelled". So another device does not write it, and its views do not offer the cancel.
#[test]
fn a_waiting_stop_is_not_cancelled_from_another_device() {
    // (placed with the permission: it waits armed; without: it waits asking)
    for (auto, waiting) in [(true, stop::ARMED), (false, stop::ASK)] {
        let mut host = Host::with_market();
        let id = host.intent("place_stop", stop_input(auto)).id.unwrap();
        on_another_device(&mut host);
        let receipt = host.intent("cancel_stop", psio::to_pssz(&(id,)));
        assert_eq!(
            (receipt.refused.as_deref(), stop_on_device(&host).state),
            (Some("no stop"), waiting.to_string()),
            "the record of the device that placed it is not written over"
        );
    }
}

// ------------------------------------------------ an order's timed cancel

/// Cyd, before the cancel of his ask that the play says is a collection only for ONE: with one hand-over
/// an action EVERY send of it is one (it needs twelve).
fn a_cancel_that_collects() -> Host {
    Host::played_from(
        "tests/vectors-2",
        "collect-for-a-cancel",
        a_collection_only,
        "cyd",
    )
}

/// Cyd gives his one open order a time a minute ahead, with the permission: the view of his orders (kept
/// open), the order's id.
fn timed(host: &mut Host) -> (Query, u64) {
    let orders = host.open(ORDERS);
    let open = host.latest(&orders)["orders"].clone();
    assert_eq!(open.as_array().map(Vec::len), Some(1), "{open}");
    let id = open[0]["id"].as_u64().unwrap();
    let at = host.chain.time + 60;
    assert_eq!(
        host.intent("set_expiry", psio::to_pssz(&(id, Some(at), true)))
            .state,
        state::APPLIED
    );
    (orders, id)
}

#[test]
fn an_orders_timed_cancel_that_only_collected_is_sent_three_times_in_all_and_then_its_row_asks() {
    let mut host = a_cancel_that_collects();
    let (_orders, id) = timed(&mut host);
    host.wait(61_000);
    assert_eq!(
        (cancels(&host), host.under.len()),
        (vec![id; 3], 3),
        "each a collection only: three sends in all, and no fourth: {:?}",
        host.refused
    );
    // Whatever wakes the plugin after: nothing more by itself. The order is still open and its row asks as
    // an overdue one does. (A block ten minutes on: the device's clock goes with the chain's.)
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.block_after(600);
    let record = expiry_on_device(&host);
    assert_eq!(
        (
            cancels(&host).len(),
            first(&host.now(ORDERS))["auto"].clone(),
            record.sent != 0,
            record.sends
        ),
        (3, json!("DUE"), true, Some(3))
    );
}

#[test]
fn an_orders_timed_cancel_is_counted_on_the_device_before_it_leaves() {
    let mut host = a_cancel_that_collects();
    let (_orders, id) = timed(&mut host);
    // The cancel leaves, and its answer never comes.
    host.hold_submit = true;
    host.wait(61_000);
    let record = expiry_on_device(&host);
    assert_eq!(
        (cancels(&host), record.sent != 0, record.sends),
        (vec![id], true, Some(1)),
        "whatever becomes of the cancel or of the app, the device says it was sent, once"
    );
}

#[test]
fn a_timed_cancel_that_only_collected_and_then_went_cancels_the_order() {
    let mut host = a_cancel_that_collects();
    // (Six hand-overs an action: the first send does not bring what the order is owed, the second does.)
    let mut params = host.chain.model.s2.markets[&1].params;
    params.cover.collect_most = 6;
    let set = ex_model::stage2::Action2::SetParams { market: 1, params };
    host.act("ex", Action::Two(set)).unwrap();
    host.block();
    let (_orders, id) = timed(&mut host);
    host.wait(61_000);
    host.block();
    assert_eq!(
        (
            cancels(&host),
            host.now(ORDERS)["orders"].clone(),
            host.table_len("Expiry")
        ),
        (vec![id; 2], json!([]), 0),
        "{:?}",
        host.refused
    );
}

#[test]
fn a_timed_cancel_whose_answer_was_not_handed_is_not_sent_again() {
    let mut host = Host::with_market();
    host.hands = Hands::Nothing;
    let (_, id, _) = placed(&mut host, true);
    host.wait(61_000);
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.wait(120_000);
    assert_eq!(
        (cancels(&host), host.refused.len()),
        (vec![id], 0),
        "one cancel left, and no second"
    );
}

// ------------------------------------------------ the person's switch
//
// "Background transactions" for the exchange on this device: THE HOST'S RECORD (`Host::background`), which
// the plugin asks for and never writes. It decides for every record of the device, at the moment each is
// reached: on, what the record permits is sent by itself; off, nothing is, in a view's call either, and
// the row asks. The record is not changed by it.

const SWITCH: &str = "{ stops { id state here watching } autoPermission }";

/// The person's press on "Send without asking": whether it is on now.
fn allow(host: &mut Host) -> bool {
    psio::from_pssz(&host.view("allow_auto", psio::to_pssz(&())).unwrap()).unwrap()
}

/// (The stop's state as a view is told it, the person's switch as a view is told it.)
fn said(host: &mut Host, stops: &Query) -> (Value, Value) {
    let said = host.latest(stops);
    (
        said["stops"][0]["state"].clone(),
        said["autoPermission"].clone(),
    )
}

/// THE APP OPENS WHERE THE PERSON'S SWITCH IS `switch` AT THE HOST (alice; the one market). The plugin reads
/// the switch with the device's records, at the host's word of who is signed in: a test of what is said and
/// sent "while the switch is off" sets it BEFORE the app opens. (Set after, it is a switch the person
/// changed in the host's settings while the app was open, of which no plugin is told: the tests that mean
/// that say so.)
fn opens_with(switch: Option<bool>) -> Host {
    let mut host = Host::with_market();
    host.background = switch;
    host.sign_in("alice");
    host
}

#[test]
fn while_the_switch_is_off_an_order_past_its_time_asks_and_nothing_is_sent_in_a_views_call_either()
{
    let mut host = opens_with(Some(false));
    // (Placed with the permission on its record, and said as one that asks: `placed_for`.)
    let (orders, id, expires) = placed(&mut host, true);
    host.wait(61_000);
    assert_eq!(
        first(&host.latest(&orders))["auto"],
        json!("DUE"),
        "the row asks"
    );
    // The page's own call on seeing it due (in which a host signs on the plugin's word), a block, more time.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.block();
    host.wait(600_000);
    assert_eq!(
        (cancels(&host), host.under.len(), host.unsent.len()),
        (Vec::new(), 0, 0),
        "off: the plugin sent nothing, and asked the host to send nothing"
    );
    assert_eq!(
        expiry_on_device(&host),
        Expiry {
            order: id,
            ..record(expires, true)
        },
        "the record is as the person made it: the switch does not change it"
    );
    // THE PERSON SWITCHES IT ON IN THE HOST'S SETTINGS, of which no plugin is told. The page's next call
    // asks the host: the ONE cancel, with no press.
    host.background = Some(true);
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(cancels(&host), vec![id]);
    assert_eq!(
        host.under,
        vec![format!("cancel order {id} at the time you set")]
    );
    assert_eq!(host.latest(&orders)["autoPermission"], json!(true));
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
}

#[test]
fn the_host_is_asked_for_the_switch_at_an_orders_time_whatever_it_was_when_the_order_was_placed() {
    // OFF WHEN PLACED, ON AT ITS TIME (switched on in the host's settings; no view's call since): the
    // plugin's own wake-up asks the host at that moment, and the ONE cancel leaves.
    let mut host = opens_with(Some(false));
    let (orders, id, _) = placed(&mut host, true);
    host.background = Some(true);
    host.wait(61_000);
    assert_eq!(
        cancels(&host),
        vec![id],
        "on at its time: sent, with no press and no view's call"
    );
    assert_eq!(
        host.latest(&orders)["autoPermission"],
        json!(true),
        "and the views are told what the host said"
    );

    // ON WHEN PLACED, OFF AT ITS TIME: nothing leaves, and the host is not asked to send.
    let mut host = Host::with_market();
    let (orders, _, _) = placed(&mut host, true);
    host.background = Some(false);
    host.wait(61_000);
    host.block();
    assert_eq!(
        (cancels(&host), host.under.len(), host.unsent.len()),
        (Vec::new(), 0, 0)
    );
    let said = host.latest(&orders);
    assert_eq!(
        (first(&said)["auto"].clone(), said["autoPermission"].clone()),
        (json!("DUE"), json!(false))
    );
}

#[test]
fn while_the_switch_is_off_a_reached_stop_asks_and_the_persons_press_sends_its_take() {
    let mut host = opens_with(Some(false));
    let stops = host.open(SWITCH);
    let id = host.intent("place_stop", stop_input(true)).id.unwrap();
    let shown = host.latest(&stops);
    assert_eq!(
        (
            shown["stops"][0]["state"].clone(),
            shown["autoPermission"].clone(),
            shown["stops"][0]["watching"].clone()
        ),
        (json!("ASK"), json!(false), json!(true)),
        "the view is told it asks, and that its market is watched"
    );
    assert_eq!(
        stop_on_device(&host).state,
        stop::ARMED,
        "the record is as the person placed it"
    );
    // The pool's price falls through the trigger, and goes on moving below it.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    let pool = &host.chain.model.markets[&1];
    assert!(
        auto::reached(1, pool.x, pool.y, 195, 100),
        "the trigger is reached"
    );
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        (takes(&host), host.under.len(), host.unsent.len()),
        (Vec::new(), 0, 0),
        "off: the plugin sent nothing, and asked the host to send nothing"
    );
    assert_eq!(
        stop_on_device(&host).state,
        stop::ARMED,
        "reached with the switch off, the record is as it was"
    );
    // THE PERSON'S PRESS on the stop that asks: its take as recorded, as their own transaction.
    let receipt = press(&mut host, &id);
    assert_eq!(
        (receipt.state.as_str(), takes(&host), host.under.len()),
        (state::APPLIED, vec![recorded()], 0)
    );
    assert_eq!(said(&mut host, &stops).0, json!("DONE"));
}

#[test]
fn the_host_is_asked_for_the_switch_when_a_stops_price_is_reached_whatever_it_was_when_it_was_placed(
) {
    // OFF WHEN PLACED, ON WHEN REACHED (switched on in the host's settings; no view's call since).
    let mut host = opens_with(Some(false));
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    assert_eq!(said(&mut host, &stops), (json!("ASK"), json!(false)));
    host.background = Some(true);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(
        takes(&host),
        vec![recorded()],
        "on when reached: ONE take, with no press"
    );
    assert_eq!(
        host.under,
        vec!["your stop: sell when the price is reached".to_string()]
    );
    assert_eq!(said(&mut host, &stops), (json!("DONE"), json!(true)));

    // ON WHEN PLACED, OFF WHEN REACHED: nothing leaves, and the host is not asked to send.
    let mut host = Host::with_market();
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    assert_eq!(said(&mut host, &stops), (json!("ARMED"), json!(true)));
    host.background = Some(false);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        (takes(&host), host.under.len(), host.unsent.len()),
        (Vec::new(), 0, 0)
    );
    assert_eq!(said(&mut host, &stops), (json!("ASK"), json!(false)));
    // ON AGAIN, it is armed again (it was not changed): the pool's next change that reaches it sends it.
    host.background = Some(true);
    host.act("bob", take(1, 1, 5_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(takes(&host), vec![recorded()]);
    assert_eq!(said(&mut host, &stops), (json!("DONE"), json!(true)));
}

// THE SWITCH CHANGED WHILE THE APP IS OPEN. The person changes it in the host's settings, of which no plugin is
// told: the plugin holds what the host last said. A PLACING ASKS THE HOST, ONCE: a stop placed, an order placed
// with a time and a time set are told by the switch as it is at that moment. At the price or the time the host
// is asked again, as for every record: placed over a switch that is off, nothing goes by itself.

/// (An order's row as a view is told it, the person's switch as a view is told it.)
fn said_of_order(host: &mut Host, orders: &Query) -> (Value, Value) {
    let told = host.latest(orders);
    (first(&told)["auto"].clone(), told["autoPermission"].clone())
}

/// Alice's order with NO time, resting: the view of her orders, the order's id.
fn placed_with_no_time(host: &mut Host) -> (Query, u64) {
    let orders = host.open(ORDERS);
    assert_eq!(
        host.intent("place_limit", resting(None, true)).state,
        state::APPLIED
    );
    host.block();
    let id = first(&host.latest(&orders))["id"].as_u64().unwrap();
    (orders, id)
}

#[test]
fn a_stop_placed_after_the_switch_was_turned_off_asks_at_once_and_is_not_sent_at_its_price() {
    let mut host = Host::with_market();
    let stops = host.open(SWITCH);
    host.background = Some(false);
    let asked = host.switch_asked;
    host.intent("place_stop", stop_input(true));
    assert_eq!(
        (host.switch_asked - asked, said(&mut host, &stops)),
        (1, (json!("ASK"), json!(false))),
        "placed over a switch that is off, the stop says it goes by itself (or the host was not asked once)"
    );
    // ITS PRICE IS PASSED: the host is asked again, nothing leaves, and the row goes on asking.
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            host.unsent.len(),
            said(&mut host, &stops)
        ),
        (Vec::new(), 0, 0, (json!("ASK"), json!(false))),
        "placed over a switch that is off, the stop was sent at its price"
    );
}

#[test]
fn an_order_placed_with_a_time_after_the_switch_was_turned_off_asks_at_once_and_is_not_cancelled_at_its_time(
) {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.background = Some(false);
    let asked = host.switch_asked;
    let expires = host.chain.time + 60;
    assert_eq!(
        host.intent("place_limit", resting(Some(expires), true))
            .state,
        state::APPLIED
    );
    host.block();
    assert_eq!(
        (host.switch_asked - asked, said_of_order(&mut host, &orders)),
        (1, (json!("ASK"), json!(false))),
        "placed over a switch that is off, the order says it is cancelled by itself (or the host was not asked once)"
    );
    // ITS TIME COMES: the host is asked again, nothing leaves, and the row asks.
    host.wait(61_000);
    host.block();
    assert_eq!(
        (
            cancels(&host),
            host.under.len(),
            host.unsent.len(),
            said_of_order(&mut host, &orders)
        ),
        (Vec::new(), 0, 0, (json!("DUE"), json!(false))),
        "placed over a switch that is off, the order was cancelled at its time"
    );
}

#[test]
fn a_time_set_after_the_switch_was_turned_off_asks_at_once_and_the_order_is_not_cancelled_at_that_time(
) {
    let mut host = Host::with_market();
    let (orders, id) = placed_with_no_time(&mut host);
    host.background = Some(false);
    let asked = host.switch_asked;
    let expires = host.chain.time + 60;
    assert_eq!(
        host.intent("set_expiry", psio::to_pssz(&(id, Some(expires), true)))
            .state,
        state::APPLIED
    );
    assert_eq!(
        (host.switch_asked - asked, said_of_order(&mut host, &orders)),
        (1, (json!("ASK"), json!(false))),
        "set over a switch that is off, the time says the order is cancelled by itself (or the host was not asked once)"
    );
    // THAT TIME COMES: the host is asked again, nothing leaves, and the row asks.
    host.wait(61_000);
    host.block();
    assert_eq!(
        (
            cancels(&host),
            host.under.len(),
            host.unsent.len(),
            said_of_order(&mut host, &orders)
        ),
        (Vec::new(), 0, 0, (json!("DUE"), json!(false))),
        "set over a switch that is off, the order was cancelled at that time"
    );
}

#[test]
fn turned_on_after_the_app_opened_what_is_placed_then_is_told_as_going_by_itself_at_once() {
    // (The app opened while the switch was off; the person turned it on in the host's settings.)
    let mut host = opens_with(Some(false));
    let stops = host.open(SWITCH);
    host.background = Some(true);
    host.intent("place_stop", stop_input(true));
    let stop = said(&mut host, &stops);

    let mut host = opens_with(Some(false));
    let orders = host.open(ORDERS);
    host.background = Some(true);
    let expires = host.chain.time + 3600;
    assert_eq!(
        host.intent("place_limit", resting(Some(expires), true))
            .state,
        state::APPLIED
    );
    host.block();
    let placed = said_of_order(&mut host, &orders);

    let mut host = opens_with(Some(false));
    let (orders, id) = placed_with_no_time(&mut host);
    host.background = Some(true);
    let expires = host.chain.time + 3600;
    assert_eq!(
        host.intent("set_expiry", psio::to_pssz(&(id, Some(expires), true)))
            .state,
        state::APPLIED
    );
    let set = said_of_order(&mut host, &orders);

    let armed = (json!("ARMED"), json!(true));
    assert_eq!(
        (stop, placed, set),
        (armed.clone(), armed.clone(), armed),
        "a stop placed, an order placed with a time, a time set: over a switch that is on now, one says it asks"
    );
}

#[test]
fn switched_off_after_a_stop_and_a_timed_order_were_placed_they_are_said_as_asking_from_the_next_views_call_on(
) {
    let mut host = Host::with_market();
    let stops = host.open(SWITCH);
    let orders = host.open(ORDERS);
    host.intent("place_stop", stop_input(true));
    let expires = host.chain.time + 3600;
    assert_eq!(
        host.intent("place_limit", resting(Some(expires), true))
            .state,
        state::APPLIED
    );
    host.block();
    // THE PERSON TURNS THE SWITCH OFF in the host's settings, of which no plugin is told. THE NEXT VIEW'S CALL
    // (the page's own, long before the price or the time): the host is asked, and both rows are told as
    // asking. Neither goes on saying it goes by itself.
    host.background = Some(false);
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    assert_eq!(
        (said(&mut host, &stops), said_of_order(&mut host, &orders)),
        ((json!("ASK"), json!(false)), (json!("ASK"), json!(false))),
        "after a view's call a row still says it goes by itself over a switch that is off"
    );
}

#[test]
fn the_one_question_is_put_by_the_host_at_the_persons_press_and_never_before() {
    let mut host = opens_with(None);
    let stops = host.open(SWITCH);
    assert_eq!(
        host.latest(&stops)["autoPermission"],
        json!(false),
        "never asked is off"
    );
    // The app's opening, the page's own call, a stop placed, a stop reached: nobody is asked.
    assert!(host.view("tick", psio::to_pssz(&())).is_ok());
    host.intent("place_stop", stop_input(true));
    assert_eq!(said(&mut host, &stops), (json!("ASK"), json!(false)));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(
        (host.asked.len(), takes(&host)),
        (0, Vec::new()),
        "the plugin has nobody asked by itself"
    );
    // THE PERSON'S PRESS: the host puts ITS question, with the exchange's purposes as the exchange's own.
    assert!(allow(&mut host), "allowed");
    assert_eq!(host.asked, vec![(auto::REASON.to_string(), true)]);
    assert!(
        (1..=psibase_client_plugin::host::BACKGROUND_REASON_MAX)
            .contains(&auto::REASON.chars().count())
            && !auto::REASON.chars().any(char::is_control),
        "plain words of one line, within what a host takes"
    );
    // ALLOWED, WHAT IS ALREADY DUE GOES IN THAT SAME PRESS: the stop's price is reached by the pool as the
    // live picture holds it, so its take left now, with no change of the pool to wait for.
    assert_eq!(
        (takes(&host), host.under.clone()),
        (
            vec![recorded()],
            vec!["your stop: sell when the price is reached".to_string()]
        )
    );
    assert_eq!(said(&mut host, &stops), (json!("DONE"), json!(true)));
    // Pressed again while it is on: on, and the host asks nobody.
    assert!(allow(&mut host));
    assert_eq!(host.asked.last(), Some(&(auto::REASON.to_string(), false)));
    assert_eq!(takes(&host).len(), 1);
}

#[test]
fn allowed_a_stop_already_past_its_price_goes_in_that_press_only_from_a_live_picture() {
    let mut host = opens_with(None);
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // The node stops following: what the plugin holds of the pool is a snapshot, which may be old.
    host.end_subscriptions("no-place");
    host.follows = false;
    assert!(allow(&mut host));
    let shown = host.latest(&stops);
    assert_eq!(
        (
            takes(&host),
            shown["stops"][0]["state"].clone(),
            shown["stops"][0]["watching"].clone(),
            shown["autoPermission"].clone()
        ),
        (Vec::new(), json!("ARMED"), json!(false), json!(true)),
        "a picture that is not live is not acted on: armed, not watched, nothing sent"
    );
}

#[test]
fn a_no_to_the_one_question_leaves_every_stop_asking_and_only_not_now_is_kept() {
    // "NOT NOW": the host keeps it as off; asked again, it answers no and puts no question.
    let mut host = opens_with(None);
    host.person = Person::NotNow;
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    assert!(!allow(&mut host));
    assert!(!allow(&mut host));
    assert_eq!(
        host.asked,
        vec![
            (auto::REASON.to_string(), true),
            (auto::REASON.to_string(), false)
        ]
    );
    assert_eq!(said(&mut host, &stops), (json!("ASK"), json!(false)));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    assert_eq!(
        (takes(&host), host.under.len()),
        (Vec::new(), 0),
        "not allowed: nothing is sent by itself"
    );

    // CLOSED WITH NOTHING PRESSED: no; nothing is kept, and the next press has the question put again.
    let mut host = opens_with(None);
    host.person = Person::Closes;
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    assert!(!allow(&mut host));
    assert_eq!(said(&mut host, &stops), (json!("ASK"), json!(false)));
    host.person = Person::Allows;
    assert!(allow(&mut host));
    assert_eq!(host.asked, vec![(auto::REASON.to_string(), true); 2]);
    // ALLOWED: the stop the person already had is armed. Its price is not reached: nothing is sent.
    assert_eq!(said(&mut host, &stops), (json!("ARMED"), json!(true)));
    assert_eq!(takes(&host), Vec::new());
}

/// Pressed with the switch off and only collected; then the switch on, and reached again.
#[test]
fn a_stop_pressed_while_the_switch_was_off_that_only_collected_goes_by_itself_once_it_is_on_and_the_press_is_counted(
) {
    // (Dave's sale, which every send of only collects for ONE; his stop for it, which any price reaches.)
    let mut host = a_sale_that_collects();
    // (The app opens with the switch off: the plugin reads it at the host's word of who is signed in.)
    host.background = Some(false);
    host.sign_in("dave");
    let id = host.intent("place_stop", sale_stop(true)).id.unwrap();
    // THE PERSON'S PRESS (the switch is off: the stop asks): one send, a collection only. Not done: the
    // stop waits again as it was placed, and the row asks and says for how many it collected.
    let receipt = press(&mut host, &id);
    assert_eq!(
        (receipt.state.as_str(), receipt.collected),
        (state::COLLECTED, Some(1))
    );
    let record = stop_on_device(&host);
    assert_eq!(
        (record.state.as_str(), record.collected),
        (stop::ARMED, Some(1)),
        "armed again"
    );
    let shown = shown_stop(&mut host);
    assert_eq!(
        (shown["state"].clone(), shown["collected"].clone()),
        (json!("ASK"), json!(1))
    );
    the_pool_changes(&mut host);
    assert_eq!(takes(&host).len(), 1, "still off: nothing goes by itself");
    // THE SWITCH IS TURNED ON, and the pool reaches it again: it goes by itself. THE COUNT CARRIES OVER: the
    // press was one of its sends, so TWO more leave, three in all, and no fourth; then it asks.
    host.background = Some(true);
    the_pool_changes(&mut host);
    assert_eq!(
        (takes(&host), host.under.len()),
        (vec![sale(); 3], 2),
        "three in all, the press among them: {:?}",
        host.refused
    );
    let record = stop_on_device(&host);
    assert_eq!((record.state.as_str(), record.sends), (stop::ASK, Some(3)));
    the_pool_changes(&mut host);
    assert_eq!(takes(&host).len(), 3);
}

#[test]
fn allowed_at_the_one_question_an_order_past_its_time_is_cancelled_in_that_call() {
    let mut host = opens_with(None);
    let (orders, id, _) = placed(&mut host, true);
    host.wait(61_000);
    assert_eq!(
        (first(&host.latest(&orders))["auto"].clone(), cancels(&host)),
        (json!("DUE"), Vec::new())
    );
    assert!(allow(&mut host));
    assert_eq!(
        cancels(&host),
        vec![id],
        "what waited for the switch is looked at in the call that allowed it"
    );
    host.block();
    assert_eq!(host.latest(&orders)["orders"], json!([]));
}

#[test]
fn the_one_question_is_asked_for_by_the_exchanges_own_view_alone() {
    let mut host = opens_with(None);
    assert!(host
        .call_on("other", "other/view", "allow_auto", psio::to_pssz(&()))
        .unwrap_err()
        .contains(api::NOT_YOURS));
    assert!(
        host.asked.is_empty(),
        "another app's view has nobody asked through the exchange's plugin"
    );
}

/// BOB HAS A STOP OF HIS OWN ON THIS DEVICE, placed while he was signed in here before alice (a device keeps
/// each person's records apart: hers are not his, nor his hers). Then the app opens for alice, where her
/// switch at the host is `switch`. (The played host keeps ONE switch, whoever is signed in: a test sets it
/// to the next person's own.)
fn opens_where_bob_has_a_stop_of_his_own(switch: Option<bool>) -> Host {
    let mut host = Host::with_market();
    host.sign_in("bob");
    host.intent("place_stop", stop_input(true));
    host.background = switch;
    host.sign_in("alice");
    host
}

#[test]
fn an_answer_to_the_one_question_that_comes_after_another_person_signed_in_is_not_said_of_them() {
    let mut host = opens_where_bob_has_a_stop_of_his_own(None);
    host.intent("place_stop", stop_input(true));
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // ALICE PRESSES "Send without asking" and allows it at the host's question: her answer is on its way.
    host.hold = vec!["background_ask"];
    let request = host.send("ex", VIEW, "allow_auto", psio::to_pssz(&()));
    // BOB SIGNS IN on the module as it runs; his own switch is off. Then her answer arrives.
    host.background = Some(false);
    host.becomes("bob");
    let his = host.open(SWITCH);
    host.answer_held();
    let reply = host.replies.remove(&request).expect("her call is answered");
    assert_eq!(
        (
            psio::from_pssz::<bool>(&reply.body).unwrap(),
            takes(&host),
            host.under.len(),
            said(&mut host, &his)
        ),
        (false, Vec::new(), 0, (json!("ASK"), json!(false))),
        "it was not said of bob: nothing of his is sent, and his stop asks"
    );
}

#[test]
fn the_hosts_word_on_the_switch_that_comes_after_another_person_signed_in_is_not_said_of_them() {
    let mut host = opens_where_bob_has_a_stop_of_his_own(Some(true));
    host.intent("place_stop", stop_input(true));
    // ALICE'S STOP IS REACHED: the plugin asks the host for her switch at that moment. It is on, and the
    // host's word is on its way.
    host.hold = vec!["background"];
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    // BOB SIGNS IN on the module as it runs; his own switch is off. Then the word on hers arrives.
    host.hold.clear();
    host.background = Some(false);
    host.becomes("bob");
    let his = host.open(SWITCH);
    host.answer_held();
    assert_eq!(
        (takes(&host), host.under.len(), said(&mut host, &his)),
        (Vec::new(), 0, (json!("ASK"), json!(false))),
        "it was not said of bob: nothing of his is sent, and his stop asks"
    );
}

// ------------------------------------------------ this device begins to watch a stop
//
// AN ARMED STOP IS LOOKED AT AT THE MOMENT THIS DEVICE BEGINS TO WATCH IT WITH A LIVE PICTURE, exactly as at
// a change of the pool: where its market's picture becomes live (the app's opening, a market opened later,
// a connection that came back), where the person places it in a market that is live already, and where the
// device's records are read while the market is live. One that is past its price by then is not left for
// the pool's next change, which a quiet pool may be long in making. LIVE IS: A BLOCK HAS FOLLOWED THE ANSWER
// THAT MADE THE PICTURE. At the answer itself nothing is looked at: a node that answers and does not follow
// ends the stream right after it, and what is held then is a snapshot.

/// Alice's armed stop, and THE POOL GONE THROUGH ITS PRICE WHILE THE APP WAS CLOSED on this device: in a
/// block that ended before the app opens, so that no `poolChanged` of it ever arrives here.
fn a_stop_the_pool_went_past_while_the_app_was_closed(host: &mut Host) {
    host.intent("place_stop", stop_input(true));
    host.closed_for(1);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.closed_for(60);
}

#[test]
fn a_stop_past_its_price_when_its_markets_picture_becomes_live_sends_its_one_take_with_no_change_of_the_pool(
) {
    let mut host = Host::with_market();
    a_stop_the_pool_went_past_while_the_app_was_closed(&mut host);
    // THE APP OPENS on the list of markets: no view shows the stop's market, no key is pressed. Its market
    // is held (the plugin's own interest), and no block has followed the answer yet.
    host.sign_in("alice");
    let list = host.open("{ markets { id } }");
    host.latest(&list);
    assert_eq!(
        (takes(&host), stop_on_device(&host).state),
        (Vec::new(), stop::ARMED.to_string()),
        "held, and not yet live: nothing is looked at by the answer alone"
    );
    // A BLOCK FOLLOWS, with nothing of the market in it: the picture is live, and the ONE take leaves.
    host.block();
    assert_eq!(
        (takes(&host), host.under.clone()),
        (
            vec![recorded()],
            vec!["your stop: sell when the price is reached".to_string()]
        ),
        "{:?}",
        host.refused
    );
    // Blocks go on, a view opens the market (the one subscription is opened anew and its answer makes the
    // market anew), the pool moves on below the trigger: never again, and the send was counted.
    host.block();
    let stops = host.open(STOPS);
    host.block();
    host.act("bob", take(1, 1, 50_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    let record = stop_on_device(&host);
    assert_eq!(
        (
            takes(&host).len(),
            record.sends,
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (1, Some(1), json!("DONE")),
        "at most once, and counted"
    );
}

#[test]
fn while_the_switch_is_off_a_stop_past_its_price_when_its_picture_becomes_live_asks_and_nothing_is_sent(
) {
    let mut host = Host::with_market();
    a_stop_the_pool_went_past_while_the_app_was_closed(&mut host);
    let record = stop_on_device(&host);
    // SWITCHED OFF IN THE HOST'S SETTINGS while the app was closed. It opens, and blocks follow.
    host.background = Some(false);
    host.sign_in("alice");
    let stops = host.open(SWITCH);
    host.block();
    host.block();
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            host.unsent.len(),
            stop_on_device(&host)
        ),
        (Vec::new(), 0, 0, record),
        "off: the plugin sent nothing, asked the host to send nothing, and the record is as it was"
    );
    assert_eq!(
        said(&mut host, &stops),
        (json!("ASK"), json!(false)),
        "the row asks"
    );
    // SWITCHED ON AGAIN IN THE HOST'S SETTINGS, of which no plugin is told. The connection is lost and
    // comes back (the person refreshes): where the picture becomes live again the host is asked, and the
    // ONE take leaves, with no change of the pool.
    host.background = Some(true);
    host.end_subscriptions("lost");
    host.view("refresh", psio::to_pssz(&())).unwrap();
    host.block();
    assert_eq!(
        (takes(&host), said(&mut host, &stops)),
        (vec![recorded()], (json!("DONE"), json!(true))),
        "the host is asked at that moment: {:?}",
        host.refused
    );
}

#[test]
fn a_stop_past_its_price_is_not_sent_from_a_picture_that_is_held_and_did_not_become_live() {
    let mut host = Host::with_market();
    a_stop_the_pool_went_past_while_the_app_was_closed(&mut host);
    // THE APP OPENS ON A NODE THAT ANSWERS AND DOES NOT FOLLOW: the pool is held, past the stop's price,
    // and it is a snapshot. (The first subscription the played host is asked for is answered and then told
    // `no-place`; it has been asked for none since the app was closed.)
    host.follows = false;
    host.subscribed_taken();
    host.sign_in("alice");
    let stops = host.open(STOPS);
    host.block();
    host.block();
    let shown = host.latest(&stops);
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            shown["stops"][0]["state"].clone(),
            shown["stops"][0]["watching"].clone(),
            shown["market"]["pool"].is_object()
        ),
        (Vec::new(), 0, json!("ARMED"), json!(false), true),
        "held and not live: armed, not watched, nothing sent"
    );
    // THE NODE HAS A PLACE AGAIN and the person refreshes: the new answer makes the market anew, a block
    // follows it, and the picture is live: the ONE take.
    host.view("refresh", psio::to_pssz(&())).unwrap();
    host.place();
    host.block();
    assert_eq!(takes(&host), vec![recorded()], "{:?}", host.refused);
}

#[test]
fn a_market_made_live_a_second_time_does_not_send_a_stop_that_is_already_sent() {
    let mut host = Host::with_market();
    a_stop_the_pool_went_past_while_the_app_was_closed(&mut host);
    // The app opens on the stop's market (a view shows it, so its picture is kept whatever becomes of the
    // stop), the picture becomes live, the ONE take leaves, the chain takes it, AND NO REPLY COMES: the stop
    // is SENT, its result not known.
    host.no_reply = Some(true);
    host.sign_in("alice");
    let stops = host.open(STOPS);
    host.block();
    host.no_reply = None;
    // THE CONNECTION IS LOST AND COMES BACK (the person refreshes): the new answer makes the market anew, a
    // block follows it, and the picture is live a second time.
    host.end_subscriptions("lost");
    host.view("refresh", psio::to_pssz(&())).unwrap();
    host.block();
    host.block();
    let shown = host.latest(&stops);
    assert_eq!(
        (
            host.under.len(),
            takes(&host).len(),
            shown["stops"][0]["state"].clone(),
            host.followed(&stops)
        ),
        (1, 1, json!("SENT"), true),
        "live again, and a take is not harmless twice: ONE left this device"
    );
}

/// A view shows market 1, its picture is live, and the pool's price is already below 1.95.
fn a_live_market_past_the_stops_price(host: &mut Host) -> Query {
    let stops = host.open(STOPS);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    stops
}

#[test]
fn a_stop_placed_past_its_price_in_a_market_that_is_live_sends_its_one_take_in_the_placing_call() {
    let mut host = Host::with_market();
    let stops = a_live_market_past_the_stops_price(&mut host);
    // THE PERSON PLACES THE STOP: this device begins to watch it, with a live picture, and it is past its
    // price. Its ONE take leaves in that call: no change of the pool, no block.
    let receipt = host.intent("place_stop", stop_input(true));
    assert_eq!(
        (
            receipt.state.as_str(),
            takes(&host),
            host.under.clone(),
            stop_on_device(&host).sends,
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (
            state::APPLIED,
            vec![recorded()],
            vec!["your stop: sell when the price is reached".to_string()],
            Some(1),
            json!("DONE")
        ),
        "{:?}",
        host.refused
    );
}

#[test]
fn while_the_switch_is_off_a_stop_placed_past_its_price_asks_at_once_and_nothing_is_sent() {
    let mut host = opens_with(Some(false));
    let stops = a_live_market_past_the_stops_price(&mut host);
    host.latest(&stops);
    let asked = host.switch_asked;
    host.intent("place_stop", stop_input(true));
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            host.unsent.len(),
            stop_on_device(&host).state
        ),
        (Vec::new(), 0, 0, stop::ARMED.to_string()),
        "off: the plugin sent nothing, asked the host to send nothing, and the record is as placed"
    );
    assert_eq!(
        (
            host.switch_asked - asked,
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (1, json!("ASK")),
        "the host was asked for the switch in the placing call, and the row asks at once"
    );
}

/// (The played host keeps ONE switch, whoever is signed in: it is set to hers as it is when she signs in
/// again. The played device keeps each person's records apart: bob has none here, and hers are not his.)
#[test]
fn a_stop_past_its_price_is_sent_where_the_persons_own_records_are_read_again_while_its_market_is_live(
) {
    // Alice's stop is armed and past its price; her switch is off, so nothing was sent.
    let mut host = opens_with(Some(false));
    let stops = a_live_market_past_the_stops_price(&mut host);
    host.intent("place_stop", stop_input(true));
    host.block();
    // BOB SIGNS IN on the app as it runs, AND THEN SHE AGAIN, her switch turned on meanwhile. The view
    // still shows the market: its picture is held and live, and no new answer comes for it. Her records are
    // read: this device begins to watch her stop again, and its ONE take leaves, with no change of the pool
    // and no block.
    host.becomes("bob");
    host.background = Some(true);
    host.becomes("alice");
    assert_eq!(
        (
            takes(&host),
            host.under.clone(),
            host.latest(&stops)["stops"][0]["state"].clone()
        ),
        (
            vec![recorded()],
            vec!["your stop: sell when the price is reached".to_string()],
            json!("DONE")
        ),
        "{:?}",
        host.refused
    );
}

#[test]
fn a_stop_placed_past_its_price_in_a_market_that_is_held_and_not_live_is_not_sent_and_nothing_asks()
{
    let mut host = Host::with_market();
    let stops = a_live_market_past_the_stops_price(&mut host);
    // The node stops following: what is held of the pool is a snapshot.
    host.end_subscriptions("no-place");
    host.follows = false;
    let asked = host.switch_asked;
    host.intent("place_stop", stop_input(true));
    let shown = host.latest(&stops);
    assert_eq!(
        (
            takes(&host),
            host.under.len(),
            host.switch_asked - asked,
            shown["stops"][0]["state"].clone(),
            shown["stops"][0]["watching"].clone(),
            shown["market"]["pool"].is_object()
        ),
        (Vec::new(), 0, 1, json!("ARMED"), json!(false), true),
        "held and not live: nothing leaves, and the host is asked for the switch once, by the placing"
    );
}

// ------------------------------------------------ the records of an older build

/// The device's records AS THEY WERE WRITTEN before the counts were kept.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct ExpiryBefore {
    order: u64,
    market: u32,
    expires: u32,
    auto: bool,
    sent: u32,
}
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct StopBefore {
    id: String,
    market: u32,
    side: u8,
    trigger_quote: u64,
    trigger_base: u64,
    amount: u64,
    worst_quote: u64,
    worst_base: u64,
    at_least: u64,
    state: String,
    made: u32,
    device: String,
    tx: Option<String>,
    refused: Option<String>,
    ended: u32,
}

#[test]
fn an_expiration_written_before_the_count_was_kept_still_reads() {
    let before = ExpiryBefore {
        order: 7,
        market: 1,
        expires: 200,
        auto: true,
        sent: 150,
    };
    assert_eq!(
        psio::from_pssz::<Expiry>(&psio::to_pssz(&before)).ok(),
        Some(Expiry {
            sent: 150,
            ..record(200, true)
        }),
        "as it was, and with no count"
    );
}

#[test]
fn a_stop_written_before_the_counts_were_kept_still_reads() {
    let before = StopBefore {
        id: "s".into(),
        market: 1,
        side: 1,
        trigger_quote: 3,
        trigger_base: 2,
        amount: 10,
        worst_quote: 1,
        worst_base: 1,
        at_least: 9,
        state: stop::SENT.into(),
        made: 40,
        device: "here".into(),
        tx: None,
        refused: Some("late".into()),
        ended: 50,
    };
    assert_eq!(
        psio::from_pssz::<StopRec>(&psio::to_pssz(&before)).ok(),
        Some(StopRec {
            at_least: 9,
            made: 40,
            refused: Some("late".into()),
            ended: 50,
            ..a_stop(1, stop::SENT)
        }),
        "as it was, and with no count, nothing collected, nothing unread"
    );
}

// ------------------------------------------------ a `login` word, and what was promised for later
//
// WHAT THE PLUGIN PROMISED TO DO LATER (an order's cancel at its time, an armed stop's take at its price) it
// does from what it holds in memory, read from the device's records. The `login` handler empties that memory
// where the word names another account. These tests say what is still done after such a word, with a view's
// live query open over it all and with none.

/// What reaches the plugin between the promise and its moment.
#[derive(Clone, Copy, Debug)]
enum Word {
    /// Nothing.
    None,
    /// ANOTHER APP'S PLUGIN sends a `login` request that names another account. Not the host's word: who is
    /// signed in did not change.
    Others,
    /// The same, and then one that names the person again.
    OthersAndBack,
    /// Another app's `login` request that names NOBODY, while the person is signed in.
    OthersNobody,
    /// THE HOST'S OWN WORD: another person signs in on the app as it runs, and then the first one again. (The
    /// played device keeps each person's records apart: the other person has none here.)
    HostsAndBack,
}

/// A `login` request from another app's plugin, naming `user`: whether it was answered (not failed).
fn login_from_another_app(host: &mut Host, user: &str) -> bool {
    let named = (user.to_string(), "ex".to_string(), "c0ffee".to_string());
    host.call_on("other", "other/plugin", "login", psio::to_pssz(&named))
        .is_ok()
}

fn arrives(host: &mut Host, word: Word) {
    match word {
        Word::None => {}
        Word::Others => {
            login_from_another_app(host, "bob");
        }
        Word::OthersAndBack => {
            login_from_another_app(host, "bob");
            login_from_another_app(host, "alice");
        }
        Word::OthersNobody => {
            login_from_another_app(host, "");
        }
        Word::HostsAndBack => {
            host.becomes("bob");
            host.becomes("alice");
        }
    }
}

/// Alice's order with a time a minute ahead, armed (her switch is on). Then `word` reaches the plugin, and
/// then the time passes on the device with no block and NO FURTHER QUERY OR INTENT OF A VIEW. `view`: the
/// view that shows her orders stays open over it all; false: it was closed before the word came. The orders
/// whose cancel left the plugin, and her order.
fn cancelled_at_its_time(view: bool, word: Word) -> (Vec<u64>, u64) {
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    if !view {
        host.close(orders);
    }
    arrives(&mut host, word);
    host.wait(61_000);
    (cancels(&host), id)
}

/// Alice's armed stop (her switch is on). Then `word` reaches the plugin, and then the pool's price falls
/// through the stop's trigger, with NO FURTHER QUERY OR INTENT OF A VIEW. `view`: a view that lists her stops
/// and shows nothing of the stop's market stays open over it all; false: it was closed before the word
/// came. The takes that left the plugin.
fn sold_at_its_price(view: bool, word: Word) -> Vec<Action> {
    let mut host = Host::with_market();
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    assert_eq!(
        host.latest(&stops)["stops"][0]["state"],
        json!("ARMED"),
        "the view is told the stop goes by itself"
    );
    if !view {
        host.close(stops);
    }
    arrives(&mut host, word);
    host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    host.block();
    host.block();
    takes(&host)
}

// (With nothing in between, and no view open: the plugin keeps its own watch.)
#[test]
fn with_no_view_open_an_order_is_cancelled_at_its_time_and_an_armed_stop_sold_at_its_price() {
    let (cancelled, id) = cancelled_at_its_time(false, Word::None);
    assert_eq!(
        (cancelled, sold_at_its_price(false, Word::None)),
        (vec![id], vec![recorded()])
    );
}

// T1, a view open.
#[test]
fn an_order_is_cancelled_at_its_time_after_another_apps_login_named_another_account_while_a_view_shows_it(
) {
    let (cancelled, id) = cancelled_at_its_time(true, Word::Others);
    assert_eq!(cancelled, vec![id]);
}

// T1, no view open.
#[test]
fn an_order_is_cancelled_at_its_time_after_another_apps_login_named_another_account_with_no_view_open(
) {
    let (cancelled, id) = cancelled_at_its_time(false, Word::Others);
    assert_eq!(cancelled, vec![id]);
}

// T2, a view open.
#[test]
fn an_armed_stop_is_sold_at_its_price_after_another_apps_login_named_another_account_while_a_view_lists_it(
) {
    assert_eq!(sold_at_its_price(true, Word::Others), vec![recorded()]);
}

// T2, no view open.
#[test]
fn an_armed_stop_is_sold_at_its_price_after_another_apps_login_named_another_account_with_no_view_open(
) {
    assert_eq!(sold_at_its_price(false, Word::Others), vec![recorded()]);
}

// T3, a view open.
#[test]
fn both_are_still_acted_on_after_another_apps_login_named_another_account_and_then_the_person_again_while_a_view_is_open(
) {
    let (cancelled, id) = cancelled_at_its_time(true, Word::OthersAndBack);
    assert_eq!(
        (cancelled, sold_at_its_price(true, Word::OthersAndBack)),
        (vec![id], vec![recorded()])
    );
}

// T3, no view open: the order.
#[test]
fn an_order_is_cancelled_at_its_time_after_another_apps_login_named_another_account_and_then_the_person_again_with_no_view_open(
) {
    let (cancelled, id) = cancelled_at_its_time(false, Word::OthersAndBack);
    assert_eq!(cancelled, vec![id]);
}

// T3, no view open: the stop.
#[test]
fn an_armed_stop_is_sold_at_its_price_after_another_apps_login_named_another_account_and_then_the_person_again_with_no_view_open(
) {
    assert_eq!(
        sold_at_its_price(false, Word::OthersAndBack),
        vec![recorded()]
    );
}

// A word that names NOBODY, from another app, while the person is signed in: THEIR records are read back
// all the same (who is signed in is the host's to say, and that word did not say it). No view open.
#[test]
fn both_are_still_acted_on_after_another_apps_login_named_nobody_with_no_view_open() {
    let (cancelled, id) = cancelled_at_its_time(false, Word::OthersNobody);
    assert_eq!(
        (cancelled, sold_at_its_price(false, Word::OthersNobody)),
        (vec![id], vec![recorded()])
    );
}

// A READ OF THE DEVICE THAT FAILS DOES NOT FAIL THE WORD: it is answered, the records stay unread, and the
// next query reads them.
#[test]
fn a_login_whose_read_of_the_device_fails_is_answered_and_the_next_query_reads_the_records() {
    let mut host = Host::with_market();
    let (orders, id, _) = placed(&mut host, true);
    host.close(orders);
    host.fail_tables = true;
    let answered = login_from_another_app(&mut host, "bob");
    host.fail_tables = false;
    let orders = host.open(ORDERS);
    let shown = first(&host.latest(&orders));
    assert_eq!(
        (answered, shown["id"].clone(), shown["auto"].clone()),
        (true, json!(id), json!("ARMED"))
    );
}

// THE HOST'S OWN WORD: another person signs in on the app as it runs, and then the first one again. A view open.
#[test]
fn both_are_still_acted_on_after_another_person_signed_in_and_the_first_one_again_while_a_view_is_open(
) {
    let (cancelled, id) = cancelled_at_its_time(true, Word::HostsAndBack);
    assert_eq!(
        (cancelled, sold_at_its_price(true, Word::HostsAndBack)),
        (vec![id], vec![recorded()])
    );
}

// The same with no view open: the order.
#[test]
fn an_order_is_cancelled_at_its_time_after_another_person_signed_in_and_the_first_one_again_with_no_view_open(
) {
    let (cancelled, id) = cancelled_at_its_time(false, Word::HostsAndBack);
    assert_eq!(cancelled, vec![id]);
}

// The same with no view open: the stop.
#[test]
fn an_armed_stop_is_sold_at_its_price_after_another_person_signed_in_and_the_first_one_again_with_no_view_open(
) {
    assert_eq!(
        sold_at_its_price(false, Word::HostsAndBack),
        vec![recorded()]
    );
}

// T4: WHAT A VIEW'S OPEN LIVE QUERIES ARE TOLD at another app's `login` that names another account. Every
// answer since that word: of the orders, [pending, the order's `auto`, the switch]; of the stops, [pending,
// the stop's state, `here`, `watching`, the switch].
#[test]
fn what_a_views_open_queries_are_told_at_another_apps_login_that_names_another_account() {
    let mut host = Host::with_market();
    let (orders, _, _) = placed(&mut host, true);
    let stops = host.open(SWITCH);
    host.intent("place_stop", stop_input(true));
    // (The order's row was told as ARMED where it was placed. Whatever else the views were told so far is
    // taken off: what follows is what they are told from that word on.)
    assert_eq!(
        said(&mut host, &stops),
        (json!("ARMED"), json!(true)),
        "the view shows the stop as going by itself"
    );
    host.answers(&orders);
    login_from_another_app(&mut host, "bob");
    let told_orders: Vec<Value> = host
        .answers(&orders)
        .into_iter()
        .map(|(_, pending, answer)| {
            let data = &answer["data"];
            json!([pending, data["orders"][0]["auto"], data["autoPermission"]])
        })
        .collect();
    let told_stops: Vec<Value> = host
        .answers(&stops)
        .into_iter()
        .map(|(_, pending, answer)| {
            let (data, stop) = (&answer["data"], &answer["data"]["stops"][0]);
            json!([
                pending,
                stop["state"],
                stop["here"],
                stop["watching"],
                data["autoPermission"]
            ])
        })
        .collect();
    // THE ORDERS' VIEW IS TOLD NOTHING: what it said last stands, and is true again by the time anything
    // could be asked of it. THE STOPS' VIEW IS TOLD THE TRUTH TWICE: the stop is this device's and armed,
    // and for that moment NOT WATCHED (its market's picture was let go with the memory); then watched again.
    assert_eq!(
        (told_orders, told_stops),
        (
            Vec::new(),
            vec![
                json!([false, "ARMED", true, false, true]),
                json!([false, "ARMED", true, true, true])
            ]
        )
    );
}
