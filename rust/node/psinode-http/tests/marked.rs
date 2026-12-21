//! The hand-off of marked UI events to `x-notify`, on a real node
//! (gofractally/psibase#2856; `src/marked.rs`): the node-local database,
//! the node's thread and its service threads, the event hub and a service
//! of that name.
//!
//! `x-notify` is played by the C++ test service `MarkedOutletWriter`
//! (`packages/psibase_tests`): it writes and removes the row that turns
//! the hand-off on, and it keeps what its action `marked` is called with
//! (`/taken`). The same code under the name `x-other` is the service that
//! must not be able to turn anything on. The chain's side is played by
//! the test: it hands the hub blocks and says where the commit point is,
//! as the fork database does (`psinode-native/tests/ui_event_publish.rs`
//! has the fork database's end).
//!
//! Without the C++ build (`PSINODE_CPP_BUILD` or `PSINODE_HTTP_PREFIX`:
//! its packages and `MarkedOutletWriter.wasm`) the tests print SKIPPED;
//! under `PSINODE_REQUIRE=1` they fail.

mod support;
use psibase::{AccountNumber, Checksum256};
use psinode_native::block_context::EmittedEvent;
use psinode_native::ui_events::{EventLimits, PublishedBlock, UiEventHub};
use std::sync::Arc;
use support::{TestNode, ROOT};

const NOTIFY: &str = "x-notify";
const OTHER: &str = "x-other";
const RULE: &str = "Only x-notify may turn the hand-off of marked events on or off";

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// The stand-in's code, from the C++ build. `None`: not on this machine.
fn stand_in(name: &str) -> Option<Vec<u8>> {
    let path = support::prefix().map(|prefix| prefix.join("MarkedOutletWriter.wasm"));
    match path.filter(|path| path.exists()) {
        Some(path) => Some(std::fs::read(path).unwrap()),
        None => {
            support::missing(&format!(
                "{name}: no MarkedOutletWriter.wasm; PSINODE_CPP_BUILD (or PSINODE_HTTP_PREFIX) must name a C++ build directory with the test services"
            ));
            None
        }
    }
}

/// Installs `code` as the privileged local service `service`, with its own
/// HTTP server, the way an operator installs a local service.
fn install(node: &TestNode, service: &str, code: &[u8]) {
    let body = format!(r#"{{"service":"{service}","server":"{service}"}}"#);
    let reply = node
        .exchange(&support::post(
            "x-http",
            "/register_server",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    let mut raw = format!(
        "PUT /services/{service}?isPrivileged=1 HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: application/wasm\r\nContent-Length: {}\r\n\r\n",
        code.len()
    )
    .into_bytes();
    raw.extend_from_slice(code);
    let reply = node.exchange(&raw).unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
}

/// Gives the node an event hub and the hand-off its way onto the node's
/// thread, as `psinode` does before it serves.
fn give_hub(node: &TestNode) -> Arc<UiEventHub> {
    let hub = UiEventHub::new(EventLimits::default());
    hub.start();
    let given = hub.clone();
    let executor = node.executor.clone();
    node.on_node(move |node| {
        *node.system.ui_events.borrow_mut() = Some(given);
        node.attach_marked_outlet(Arc::new(executor));
    });
    hub
}

fn ask(node: &TestNode, service: &str, path: &str) -> (u16, String) {
    let reply = node.get(service, path).expect("a reply");
    (reply.status, reply.text())
}

fn written(node: &TestNode, service: &str, path: &str) {
    let (status, text) = ask(node, service, path);
    assert_eq!(status, 200, "{service}{path}: {text}");
}

fn refused(node: &TestNode, service: &str, path: &str) {
    let (status, text) = ask(node, service, path);
    assert_eq!(status, 500, "{service}{path}: {text}");
    assert!(text.contains(RULE), "{service}{path}: {text}");
}

// ---- the chain's side ----

fn id(n: u32, fork: u8) -> Checksum256 {
    let mut bytes = [0u8; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    bytes[31] = fork;
    Checksum256::from(bytes)
}

/// Block `n` of the fork `fork`, built on the block before it of the fork
/// `on`.
fn block(n: u32, fork: u8, on: u8, events: Vec<EmittedEvent>) -> PublishedBlock {
    PublishedBlock {
        block_num: n,
        block_id: id(n, fork),
        previous: id(n - 1, on),
        time_us: 1_000_000 * i64::from(n),
        producer: account("prod"),
        commit_num: 0,
        events,
    }
}

const UI: u64 = 1 << 56;
const STEP: u8 = 4;

/// An event of `tokens` for alice that carries the notify mark.
fn marked(bit: u64, data: &[u8]) -> EmittedEvent {
    EmittedEvent {
        service: account("tokens"),
        kind: 0,
        event: psibase::pack_history_event(
            Some(&[account("alice")]),
            bit | psibase::ui_event_mark(STEP),
            data,
        ),
    }
}

/// The same without the mark.
fn unmarked(bit: u64, data: &[u8]) -> EmittedEvent {
    EmittedEvent {
        service: account("tokens"),
        kind: 0,
        event: psibase::pack_history_event(Some(&[account("alice")]), bit, data),
    }
}

/// A public event whose service wrote the mark: the node drops it.
fn public(bit: u64, data: &[u8]) -> EmittedEvent {
    EmittedEvent {
        service: account("tokens"),
        kind: 0,
        event: psibase::pack_history_event(None, bit | psibase::ui_event_mark(STEP), data),
    }
}

// ---- what the stand-in was given ----

fn number(value: &serde_json::Value) -> u64 {
    match value {
        serde_json::Value::String(text) => text.parse().unwrap(),
        other => other
            .as_u64()
            .unwrap_or_else(|| panic!("a number: {other}")),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Every call of the stand-in's `marked`, in order: `6/0: a b` is a call
/// with block 6 of fork 0 and the events whose data is a and b. Checks of
/// each call what does not vary: no sender, the block's time, and of each
/// event its service, its one reader, and its type.
fn taken(node: &TestNode) -> Vec<String> {
    let (status, text) = ask(node, NOTIFY, "/taken");
    assert_eq!(status, 200, "{text}");
    let rows: serde_json::Value = serde_json::from_str(&text).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(n, row)| {
            assert_eq!(number(&row["n"]), n as u64, "{row}");
            assert_eq!(row["sender"], "", "{row}");
            let block = &row["block"];
            let num = number(&block["block"]) as u32;
            let id_hex = block["id"].as_str().unwrap().to_uppercase();
            let fork = u8::from_str_radix(&id_hex[62..], 16).unwrap();
            assert_eq!(id_hex, hex(id(num, fork).as_ref()), "{row}");
            assert_eq!(number(&block["time"]), 1_000_000 * u64::from(num), "{row}");
            let data: Vec<String> = block["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| {
                    assert_eq!(event["service"], "tokens", "{row}");
                    assert_eq!(event["readers"], serde_json::json!(["alice"]), "{row}");
                    let r#type = number(&event["type"]);
                    assert_eq!(psibase::ui_event_soon(r#type), Some(STEP), "{row}");
                    assert_eq!(r#type & psibase::UI_EVENT_KIND_BIT, UI, "{row}");
                    let data = event["data"].as_str().unwrap();
                    (0..data.len() / 2)
                        .map(|i| u8::from_str_radix(&data[2 * i..2 * i + 2], 16).unwrap() as char)
                        .collect()
                })
                .collect();
            format!("{num}/{fork}: {}", data.join(" "))
        })
        .collect()
}

/// The member `marked` of the node's perf record.
fn perf(node: &TestNode) -> serde_json::Value {
    let reply = node.get("x-admin", "/native/admin/perf").expect("a reply");
    assert_eq!(reply.status, 200, "{}", reply.text());
    let perf: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    perf["marked"].clone()
}

fn counts(node: &TestNode, hub: &UiEventHub) -> serde_json::Value {
    hub.drain();
    // (a posted call runs before a job posted after it)
    node.on_node(|_| ());
    perf(node)
}

#[test]
fn an_irreversible_blocks_marked_events_are_given_to_x_notify_once() {
    let Some(code) = stand_in("marked") else {
        return;
    };
    let Some(node) = TestNode::start("marked", Default::default()) else {
        return;
    };
    install(&node, NOTIFY, &code);
    install(&node, OTHER, &code);
    let hub = give_hub(&node);

    // Off is how a node starts: a block's marked events are not kept, and
    // its commit point calls nothing.
    assert_eq!(ask(&node, NOTIFY, "/read"), (200, "none".to_string()));
    assert!(!hub.marked_outlet_on());
    hub.publish(block(5, 0, 0, vec![marked(1, b"early")]));
    hub.committed(5, id(5, 0));
    assert_eq!(
        counts(&node, &hub),
        serde_json::json!({
            "on": false, "waiting": 0, "handed": 0, "blocks": 0, "takenBack": 0,
            "dropped": 0, "lag": 0, "lagMax": 0, "callsWaiting": 0, "calls": 0, "delivered": 0, "failed": 0
        })
    );
    assert!(taken(&node).is_empty());

    // Another local service, privileged like it, turns nothing on
    refused(&node, OTHER, "/on");
    assert!(!hub.marked_outlet_on());

    // x-notify writes the row: the node hears of it (whichever thread ran
    // the request) and turns the hand-off on
    written(&node, NOTIFY, "/on");
    node.eventually("the hand-off is on", || hub.marked_outlet_on());
    assert_eq!(perf(&node)["on"], true);

    // Block 6: two marked events among others; block 7: one. They wait.
    hub.publish(block(
        6,
        0,
        0,
        vec![
            marked(1, b"a"),
            unmarked(2, b"quiet"),
            public(4, b"public"),
            marked(8, b"b"),
        ],
    ));
    hub.publish(block(7, 0, 0, vec![marked(1, b"c")]));
    let waiting = counts(&node, &hub);
    assert_eq!(waiting["waiting"], 3);
    assert_eq!(waiting["calls"], 0);
    assert!(taken(&node).is_empty());

    // Block 6 is irreversible: x-notify is called with it, by the node
    // (no sender), with its two marked events and nothing else
    hub.committed(6, id(6, 0));
    node.eventually("block 6 is handed over", || taken(&node).len() == 1);
    assert_eq!(taken(&node), ["6/0: a b"]);
    // (block 7 was the newest block then: block 6 waited one block)
    assert_eq!(counts(&node, &hub)["lag"], 1);
    // Block 7 too: once each
    hub.committed(7, id(7, 0));
    node.eventually("block 7 is handed over", || taken(&node).len() == 2);
    hub.committed(7, id(7, 0));
    assert_eq!(
        counts(&node, &hub),
        serde_json::json!({
            "on": true, "waiting": 0, "handed": 3, "blocks": 2, "takenBack": 0,
            "dropped": 0, "lag": 0, "lagMax": 1, "callsWaiting": 0, "calls": 2, "delivered": 3, "failed": 0
        })
    );
    assert_eq!(taken(&node), ["6/0: a b", "7/0: c"]);

    // A fork: block 8 is the head, then another block 8 on the same block
    // 7 is, and that one becomes irreversible. The first block 8's event
    // never leaves the node.
    hub.publish(block(8, 0, 0, vec![marked(1, b"forked-away")]));
    hub.publish(block(8, 1, 0, vec![marked(1, b"d")]));
    hub.publish(block(9, 1, 1, vec![]));
    hub.committed(8, id(8, 1));
    node.eventually("the block 8 that stayed is handed over", || {
        taken(&node).len() == 3
    });
    assert_eq!(taken(&node)[2], "8/1: d");
    let forked = counts(&node, &hub);
    assert_eq!(forked["takenBack"], 1);
    assert_eq!(forked["handed"], 4);

    // A call that fails is counted and not made again, and the hand-off
    // stays on: the next block is handed over. (Five blocks left the hub
    // by now and five calls were made; four of them were taken.)
    hub.publish(block(10, 1, 1, vec![marked(1, b"fail")]));
    hub.publish(block(11, 1, 1, vec![marked(1, b"e")]));
    hub.committed(11, id(11, 1));
    node.eventually("block 11 is handed over", || taken(&node).len() == 4);
    assert_eq!(taken(&node)[3], "11/1: e");
    assert_eq!(
        counts(&node, &hub),
        serde_json::json!({
            "on": true, "waiting": 0, "handed": 6, "blocks": 5, "takenBack": 1,
            "dropped": 0, "lag": 0, "lagMax": 1, "callsWaiting": 0, "calls": 5, "delivered": 5, "failed": 1
        })
    );

    // Nobody else turns it off or removes the row
    refused(&node, OTHER, "/off");
    refused(&node, OTHER, "/remove");
    assert!(hub.marked_outlet_on());
    assert_eq!(ask(&node, OTHER, "/read"), (200, "on".to_string()));

    // x-notify turns it off: what waits is dropped and counted, and a
    // block that becomes irreversible afterwards calls nothing
    hub.publish(block(12, 1, 1, vec![marked(1, b"waits")]));
    assert_eq!(counts(&node, &hub)["waiting"], 1);
    written(&node, NOTIFY, "/off");
    node.eventually("the hand-off is off", || !hub.marked_outlet_on());
    hub.publish(block(13, 1, 1, vec![marked(1, b"late")]));
    hub.committed(13, id(13, 1));
    let off = counts(&node, &hub);
    assert_eq!(off["on"], false);
    assert_eq!(off["waiting"], 0);
    assert_eq!(off["dropped"], 1);
    assert_eq!(off["calls"], 5);
    assert_eq!(taken(&node).len(), 4);

    // On again, and off by removing the row
    written(&node, NOTIFY, "/on");
    node.eventually("the hand-off is on again", || hub.marked_outlet_on());
    hub.publish(block(14, 1, 1, vec![marked(1, b"f")]));
    hub.committed(14, id(14, 1));
    node.eventually("block 14 is handed over", || taken(&node).len() == 5);
    assert_eq!(taken(&node)[4], "14/1: f");
    written(&node, NOTIFY, "/remove");
    node.eventually("the hand-off is off", || !hub.marked_outlet_on());
    assert_eq!(ask(&node, NOTIFY, "/read"), (200, "none".to_string()));
}

/// The row is read when the node begins to serve: a node whose `x-notify`
/// turned the hand-off on before hands over from its first block.
#[test]
fn a_node_that_starts_with_the_row_on_hands_over_from_the_start() {
    let Some(code) = stand_in("marked-start") else {
        return;
    };
    let Some(node) = TestNode::start("marked-start", Default::default()) else {
        return;
    };
    install(&node, NOTIFY, &code);
    // The row is written while the node has no hub: nothing to turn on yet
    written(&node, NOTIFY, "/on");
    assert_eq!(ask(&node, NOTIFY, "/read"), (200, "on".to_string()));
    // (a node without a hub reports no hand-off at all)
    assert!(perf(&node).is_null());

    let hub = give_hub(&node);
    assert!(hub.marked_outlet_on());
    hub.publish(block(3, 0, 0, vec![marked(1, b"first")]));
    hub.committed(3, id(3, 0));
    node.eventually("block 3 is handed over", || taken(&node).len() == 1);
    assert_eq!(taken(&node), ["3/0: first"]);
}
