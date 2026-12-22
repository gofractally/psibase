//! The queries this app's own page ships (`site/src/queries/*.graphql`,
//! prepared when the page is built) and what the plugin answers them: the
//! request's bytes and the answers of a played session are kept as files
//! beside the page's tests (`site/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against
//! what the plugin now says. Bytes stay bytes from the plugin to the view.

mod live_host;

use btcbridge::ui::{status, BridgeUi};
use live_host::*;
use psibase_client_plugin::envelope::ERROR;

const BRIDGE: &str = include_str!("../../site/src/queries/bridge.graphql");
const CREDITED: &str = include_str!("../../site/src/queries/credited.graphql");
const RELAY: &str = include_str!("../../site/src/queries/relay.graphql");
const PAYOUT: &str = include_str!("../../site/src/queries/payout.graphql");

const TO: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../site/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// A bridge on regtest that holds 0.00999 for alice, who has one deposit
/// address and one withdrawal in a batch that one signer has signed.
fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains("bridge {") {
        r#""bridge":{"ready":true,"network":"regtest","token":7,"paused":false,"reason":"","required":2,"relayHeight":14,"relayTime":1700000000,"relayPaused":false,"minDeposit":1000,"minWithdrawal":10000,"serviceFee":100,"depositFeeBps":10,"nextFeeBps":10,"nextFeeAt":0}"#.to_string()
    } else if query.contains("mine(owner") {
        format!(
            r#""mine":{{"held":999000,"addresses":[{{"index":3,"address":"bcrt1qmine"}}],"withdrawals":[{{"id":9,"address":"{TO}","amount":500000,"maxFee":10000,"serviceFee":100,"status":1,"batch":3,"signed":1,"txid":"{}"}}]}}"#,
            "cd".repeat(32)
        )
    } else if query.contains("credited(") {
        r#""credited":[false,true]"#.to_string()
    // (Batch 3 is whole once two have signed; batch 4 is not yet.)
    } else if query.contains("payout(batch: 3)") {
        format!(r#""payout":"02000000{}""#, "ab".repeat(60))
    } else if query.contains("payout(") {
        r#""payout":null"#.to_string()
    } else {
        return Err("the node is not answering".to_string());
    })
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    start("alice");
    let (bridge, credited) = (Prepared::new(BRIDGE), Prepared::new(CREDITED));
    let outpoints = format!(
        r#"{{"outpoints":["{}:0","{}:1"]}}"#,
        "aa".repeat(32),
        "bb".repeat(32)
    );
    kept("bridge.request", &bridge.request("{}"));
    kept("credited.request", &credited.request(&outpoints));
    let (b, c) = (
        open(7, bridge.request("{}")),
        open(8, credited.request(&outpoints)),
    );
    let subscription = subscription();
    serve_with(&node);
    let said = |query: &Prepared, request: u64, name: &str| {
        let item = items(request).pop().expect("an answer");
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        kept(name, &item.answer);
        read
    };
    let read = said(&bridge, b, "bridge.answer");
    assert_eq!(read["data"]["user"], "alice", "{read}");
    assert_eq!(read["data"]["bridge"]["network"], "regtest", "{read}");
    assert_eq!(read["data"]["mine"]["held"], 999_000, "{read}");
    assert_eq!(
        read["data"]["mine"]["withdrawals"][0]["canCancel"], false,
        "{read}"
    );
    let read = said(&credited, c, "credited.answer");
    assert_eq!(
        read["data"]["credited"],
        serde_json::json!([false, true]),
        "{read}"
    );

    // The second signer signs, and the wallet says what is held now: the
    // page as the events leave it.
    block(subscription, 40, vec![]);
    let wallet = wallet_queries()[0].0;
    wallet_says(wallet, 40, true, 7, "0.00999000");
    items(b);
    block(
        subscription,
        42,
        vec![event(BridgeUi::Signed {
            batch: 3,
            signed: 2,
            txid: text(&"cd".repeat(32)),
        })],
    );
    kept(
        "bridge.signed.answer",
        &items(b).pop().expect("signed twice").answer,
    );
    // Paid: nothing is on its way, and the unused fee allowance is held again.
    block(
        subscription,
        43,
        vec![event(BridgeUi::Request {
            owner: account("alice"),
            id: 9,
            address: text(TO),
            amount: 500_000,
            max_fee: 10_000,
            service_fee: 100,
            status: status::PAID,
            batch: 3,
            txid: text(&"cd".repeat(32)),
            due: 0,
        })],
    );
    wallet_says(wallet, 43, true, 7, "0.01007800");
    kept("bridge.paid.answer", &items(b).pop().expect("paid").answer);

    // A batch's whole Bitcoin transaction, for whoever it pays to send to
    // Bitcoin: none while it is being signed, then its hex.
    let payout = Prepared::new(PAYOUT);
    kept("payout.request", &payout.request(r#"{"batch":3}"#));
    let (unsigned, whole) = (
        open(10, payout.request(r#"{"batch":4}"#)),
        open(11, payout.request(r#"{"batch":3}"#)),
    );
    serve_with(&node);
    kept(
        "payout.waiting.answer",
        &items(unsigned).pop().expect("not whole yet").answer,
    );
    let item = items(whole).pop().expect("the whole transaction");
    let read = payout.read(&item.answer);
    assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
    assert!(
        read["data"]["payout"]
            .as_str()
            .is_some_and(|raw| raw.starts_with("02000000")),
        "{read}"
    );
    kept("payout.answer", &item.answer);

    // The Relay screen: nothing until the relay's app has answered, then
    // its blocks, each with whether a proof may name it yet.
    let relay = Prepared::new(RELAY);
    kept("relay.request", &relay.request("{}"));
    let r = open(9, relay.request("{}"));
    serve_with(&node);
    kept(
        "relay.waiting.answer",
        &items(r).pop().expect("no relay yet").answer,
    );
    let watch = relay_queries()[0].0;
    relay_says(watch, 44, true, 14, 1_700_001_200, 2);
    let item = items(r).pop().expect("the relay's blocks");
    let read = relay.read(&item.answer);
    assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
    assert_eq!(
        read["data"]["relay"]["blocks"][1]["provable"], true,
        "{read}"
    );
    kept("relay.answer", &item.answer);
    reply(
        watch,
        ERROR,
        psio::to_pssz(&"the relay's plugin stopped".to_string()),
    );
    serve_with(&node);
    kept(
        "relay.failed.answer",
        &items(r).pop().expect("the relay's failure").answer,
    );

    // A read the node refuses: the field's failure, in words.
    start("alice");
    let failing = open(13, bridge.request("{}"));
    serve_with(&|_| Err("the node is not answering".to_string()));
    kept(
        "bridge.failed.answer",
        &items(failing).pop().expect("the failure").answer,
    );

    // A bridge that is not set up, for a visitor.
    start("");
    let nobody = open(14, bridge.request("{}"));
    serve_with(&|_| {
        Ok(r#""bridge":{"ready":false,"network":"","token":0,"paused":false,"reason":"","required":0,"relayHeight":0,"relayTime":0,"relayPaused":false,"minDeposit":0,"minWithdrawal":0,"serviceFee":0,"depositFeeBps":0,"nextFeeBps":0,"nextFeeAt":0}"#.to_string())
    });
    kept(
        "bridge.not-set-up.answer",
        &items(nobody).pop().expect("not set up").answer,
    );
}

/// THE NEXT BATCH'S START, as the page's own query is answered it: alice's
/// withdrawal waits and she allowed the app to start it (the line says
/// from when, and that it is started for her); then the time came and her
/// client refused the app's own start (the line says why, and the press is
/// hers). Kept beside the page's tests as the other answers are.
#[test]
fn the_pages_bridge_query_says_who_starts_a_batch_and_when() {
    const WHY: &str = "host: no page asked for this transaction: it needs fuel: a refill is not bought in the background";
    // (A hundred seconds before her withdrawal's batch may be made.)
    start_at(1_766_000_200, "alice");
    let bridge = Prepared::new(BRIDGE);
    let b = open(7, bridge.request("{}"));
    let subscription = subscription();
    serve_with(&|query: &str| {
        if query.contains("mine(owner") {
            Ok(format!(
                r#""mine":{{"held":488900,"addresses":[{{"index":3,"address":"bcrt1qmine"}}],"withdrawals":[{{"id":11,"address":"{TO}","amount":500000,"maxFee":10000,"serviceFee":100,"status":0,"batch":0,"signed":0,"txid":"","due":1766000300}}]}}"#
            ))
        } else {
            node(query)
        }
    });
    block(subscription, 40, vec![]);
    let (wake_request, at) = wake();
    assert_eq!(switch(true), 1);
    let item = items(b).pop().expect("waiting, and allowed");
    let read = bridge.read(&item.answer);
    assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
    assert_eq!(
        (
            &read["data"]["mine"]["startable"],
            &read["data"]["mine"]["background"],
            &read["data"]["mine"]["startSaid"]
        ),
        (
            &serde_json::json!(false),
            &serde_json::json!(true),
            &serde_json::json!("")
        ),
        "{read}"
    );
    kept("bridge.waiting.answer", &item.answer);

    woke(wake_request, at);
    assert_eq!(switch(true), 1);
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "{sent:?}");
    refused(sent[0].0, WHY);
    let item = items(b).pop().expect("refused, and hers to start");
    let read = bridge.read(&item.answer);
    assert_eq!(
        (
            &read["data"]["mine"]["startable"],
            &read["data"]["mine"]["background"],
            &read["data"]["mine"]["startSaid"]
        ),
        (
            &serde_json::json!(true),
            &serde_json::json!(true),
            &serde_json::json!(WHY)
        ),
        "{read}"
    );
    kept("bridge.startable.answer", &item.answer);
}
