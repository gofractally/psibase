//! `prove`: a proof of what happened on Ethereum is published as one
//! transaction of the bridge's own action WITH ITS EVIDENCE, a step at a
//! time, each after the one before was applied; and what is not a
//! client's to publish is refused before anything is sent.
//!
//! The broker's messages are delivered by hand (`rt::testing`): the test
//! sees every message the plugin sends, and answers as the host.

use ethereum_client_plugin::__dispatcher as plugin;
use ethereum_client_plugin::logic;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::Stamp;

const VIEW: &str = "eth/view";

/// What the plugin sent, without the runtime's own word to the host that
/// its state changed.
fn sent() -> Vec<Envelope> {
    broker::sent()
        .into_iter()
        .filter(|e| !(e.to == HOST && e.method == "card_changed"))
        .collect()
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent
        .iter()
        .position(|e| e.method == method)
        .unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

/// A new client with `user` signed in ("": a visitor). A signed-in
/// account's subscription to the bridge's events is answered: it is
/// followed, so what a proof changes the service will say.
fn start(user: &str) {
    broker::reset();
    ethereum_client_plugin::live::reset();
    broker::login(plugin, user, "eth", "c0ffee");
    let out = sent();
    if user.is_empty() {
        assert!(out.is_empty(), "a visitor follows nothing: {out:?}");
        return;
    }
    let subscribe = one(out, "subscribe");
    let update = host::Update {
        block: 40,
        answer: None,
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscribe.request, NEXT, psio::to_pssz(&update));
    assert!(sent().is_empty());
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

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../eth-relay/core/fixtures/relay-fixture.json"
    ))
    .unwrap()
}

/// One step as a proof source hands it out: a fact, its witness, and what names them.
fn step(name: &str, block: Option<&str>, batch: Option<u64>, child: Option<&str>) -> String {
    let proof = &fixture()["proofs"][name];
    serde_json::json!({ "fact": proof["fact"], "witness": proof["witness"], "block": block, "batch": batch, "child": child }).to_string()
}

fn claim_of(name: &str) -> Vec<u8> {
    let hex = fixture()["proofs"][name]["claim"]
        .as_str()
        .unwrap()
        .to_string();
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

const BLOCK: &str = "9f3c0000000000000000000000000000000000000000000000000000000000aa";

#[test]
fn a_proof_is_one_transaction_of_the_bridges_action_with_its_evidence() {
    start("alicesmith");
    // A deposit: the receipt's proof, the Ethereum block it is in, no batch.
    broker::request(
        plugin,
        VIEW,
        11,
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    let submit = one(sent(), "submit_with");
    assert_eq!(submit.to, HOST);
    let sent_with = psio::from_pssz::<args::submit_with>(&submit.body).unwrap();
    assert_eq!(sent_with.actions.len(), 1, "one action, this service's");
    assert_eq!(sent_with.actions[0].method, "deposit");
    let (block, fact_json): (String, String) = psio::from_pssz(&sent_with.actions[0].data).unwrap();
    assert_eq!(block, BLOCK);
    // The fact as the service will read it, and the claim the service will look for:
    // the fixture's (made by ethrelay-core's own example with the witness checked).
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fact_json).unwrap(),
        fixture()["proofs"]["deposit"]["fact"]
    );
    assert_eq!(sent_with.evidence.len(), 1);
    let piece = &sent_with.evidence[0];
    assert_eq!(piece.verify_service, "ethrelay+255");
    assert_eq!(piece.claim, claim_of("deposit"));
    assert_eq!(piece.claim.len(), 32);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&piece.proof).unwrap(),
        fixture()["proofs"]["deposit"]["witness"]
    );
    assert!(host::evidence_out_of_bounds(&sent_with.evidence).is_none());
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "ab".repeat(32),
            block: Some(Stamp {
                number: 45,
                id: String::new(),
            }),
        }),
    );
    let out = sent();
    // The answer is the transaction's id.
    let ids: Vec<String> =
        psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(11)).unwrap().body).unwrap();
    assert_eq!(ids, ["ab".repeat(32)]);
    let said = &logic::proofs(&step("deposit", Some(BLOCK), None, None)).unwrap()[0].text;
    assert!(
        said.starts_with("Deposit proof published (a proof of ")
            && said.ends_with("bytes, checked by ethrelay+255)"),
        "{said}"
    );
    // Followed: the credit comes by the bridge's events; nothing is read.
    assert!(out.iter().all(|e| !e.method.starts_with("read")), "{out:?}");

    // A batch's execution: the same kind of receipt, with the batch it finalizes.
    broker::request(
        plugin,
        VIEW,
        12,
        "prove",
        psio::to_pssz(&(step(
            "completed",
            Some(&format!("0x{}", BLOCK.to_uppercase())),
            Some(3),
            None,
        ),)),
    );
    let submit = one(sent(), "submit_with");
    let sent_with = psio::from_pssz::<args::submit_with>(&submit.body).unwrap();
    assert_eq!(sent_with.actions[0].method, "complete");
    let (batch, block, _fact): (u64, String, String) =
        psio::from_pssz(&sent_with.actions[0].data).unwrap();
    assert_eq!(
        (batch, block.as_str()),
        (3, BLOCK),
        "the block as the service keys it: no 0x, lower case"
    );
    assert_eq!(sent_with.evidence[0].claim, claim_of("completed"));
    // The chain's refusal is the caller's failure, in the service's words.
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"chain: Missing verified Ethereum evidence claim".to_string()),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(12))
        .unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body)
        .unwrap()
        .contains("Missing verified Ethereum evidence claim"));

    // Finality: `relay`, with the largest witness there is here (the committee's keys).
    for name in ["deposit_update", "rotation"] {
        broker::request(
            plugin,
            VIEW,
            13,
            "prove",
            psio::to_pssz(&(step(name, None, None, None),)),
        );
        let submit = one(sent(), "submit_with");
        let sent_with = psio::from_pssz::<args::submit_with>(&submit.body).unwrap();
        assert_eq!(sent_with.actions[0].method, "relay");
        let (_fact, child): (String, Option<String>) =
            psio::from_pssz(&sent_with.actions[0].data).unwrap();
        assert_eq!(child, None);
        assert_eq!(sent_with.evidence[0].claim, claim_of(name), "{name}");
        assert!(
            sent_with.evidence[0].proof.len() > 100_000
                && sent_with.evidence[0].proof.len() <= host::MAX_PROOF
        );
        // A host that carries no evidence (a browser's, today) refuses in its own words: the caller's failure.
        broker::reply(
            plugin,
            submit.request,
            ERROR,
            psio::to_pssz(
                &"refused: no verify service is known to be eth's: evidence is refused".to_string(),
            ),
        );
        let reply = sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(13))
            .unwrap();
        assert_eq!(reply.method, ERROR);
        assert!(psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .contains("evidence is refused"));
    }
    // A relay that was applied: its id. Nothing is read (Ethereum's
    // finality is the relay's own app's to say).
    broker::request(
        plugin,
        VIEW,
        14,
        "prove",
        psio::to_pssz(&(step("deposit_update", None, None, None),)),
    );
    let submit = one(sent(), "submit_with");
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "cd".repeat(32),
            block: Some(Stamp {
                number: 46,
                id: String::new(),
            }),
        }),
    );
    let out = sent();
    assert!(out.iter().all(|e| !e.method.starts_with("read")), "{out:?}");
    let ids: Vec<String> =
        psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(14)).unwrap().body).unwrap();
    assert_eq!(ids, ["cd".repeat(32)]);
    let said = &logic::proofs(&step("deposit_update", None, None, None)).unwrap()[0].text;
    assert!(
        said.starts_with("Ethereum finality published: slot "),
        "{said}"
    );
}

#[test]
fn a_proof_sources_answer_is_published_a_step_at_a_time_each_after_the_one_before_was_applied() {
    start("alicesmith");
    // What a proof source answers for a deposit: finality first, then the receipt.
    let answer = format!(
        r#"{{"pending":false,"steps":[{},{}],"already_credited":0,"txid":"0x12"}}"#,
        step("deposit_update", None, None, None),
        step("deposit", Some(BLOCK), None, None)
    );
    broker::request(plugin, VIEW, 11, "prove", psio::to_pssz(&(answer.clone(),)));
    let out = sent();
    assert_eq!(
        out.iter().filter(|e| e.method == "submit_with").count(),
        1,
        "the second waits for the first"
    );
    let submit = one(out, "submit_with");
    let first = psio::from_pssz::<args::submit_with>(&submit.body).unwrap();
    assert_eq!(
        (first.actions[0].method.as_str(), first.evidence.len()),
        ("relay", 1)
    );
    broker::reply(
        plugin,
        submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "ab".repeat(32),
            block: Some(Stamp {
                number: 45,
                id: String::new(),
            }),
        }),
    );
    let submit = one(sent(), "submit_with");
    let second = psio::from_pssz::<args::submit_with>(&submit.body).unwrap();
    assert_eq!(
        (second.actions[0].method.as_str(), &second.evidence[0].claim),
        ("deposit", &claim_of("deposit"))
    );
    // The chain refuses the second: the failure says where it stopped and what was published.
    broker::reply(
        plugin,
        submit.request,
        ERROR,
        psio::to_pssz(&"chain: ETH deposit already credited".to_string()),
    );
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(11))
        .unwrap();
    assert_eq!(reply.method, ERROR);
    let words = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(
        words.contains("step 2 of 2: ETH deposit already credited; the 1 before it were published"),
        "{words}"
    );

    // Both applied: the two ids, in order. A bare list is the same thing.
    let list = format!(
        "[{},{}]",
        step("deposit_update", None, None, None),
        step("completed", Some(BLOCK), Some(0), None)
    );
    broker::request(plugin, VIEW, 12, "prove", psio::to_pssz(&(list,)));
    for block in [47u32, 48] {
        let submit = one(sent(), "submit_with");
        broker::reply(
            plugin,
            submit.request,
            OK,
            psio::to_pssz(&host::Applied {
                id: format!("{block:064x}"),
                block: Some(Stamp {
                    number: block,
                    id: String::new(),
                }),
            }),
        );
    }
    let ids: Vec<String> = psio::from_pssz(
        &sent()
            .iter()
            .find(|e| e.in_reply_to == Some(12))
            .unwrap()
            .body,
    )
    .unwrap();
    assert_eq!(ids, [format!("{:064x}", 47), format!("{:064x}", 48)]);
    let said = &logic::proofs(&step("completed", Some(BLOCK), Some(0), None)).unwrap()[0].text;
    assert!(
        said.starts_with("Batch 0's execution on Ethereum published"),
        "{said}"
    );

    // Nothing is sent when any step cannot be: all are read first. And a source that is not ready says so.
    let refused = |text: String, why: &str| {
        let answer: Result<Vec<String>, String> = call("prove", psio::to_pssz(&(text,)));
        let words = answer.unwrap_err();
        assert!(words.contains(why), "{words}");
        assert!(sent().is_empty(), "nothing is sent for: {why}");
    };
    refused(
        format!(
            "[{},{}]",
            step("deposit_update", None, None, None),
            step("deposit", None, None, None)
        ),
        "step 2 of 2: a receipt's proof names the Ethereum block",
    );
    refused(
        r#"{"pending":true,"message":"Waiting for Ethereum mining"}"#.to_string(),
        "not ready: Waiting for Ethereum mining",
    );
    refused(
        r#"{"pending":false,"steps":[],"already_credited":1}"#.to_string(),
        "nothing to publish",
    );
    refused(
        format!("[{}]", vec!["{}"; logic::MAX_STEPS + 1].join(",")),
        "at most 136 steps",
    );
}

#[test]
fn a_proof_that_is_not_a_clients_to_publish_is_refused_before_anything_is_sent() {
    start("alicesmith");
    let refused = |step: String, why: &str| {
        let answer: Result<Vec<String>, String> = call("prove", psio::to_pssz(&(step,)));
        let words = answer.unwrap_err();
        assert!(words.contains(why), "{words}");
        assert!(sent().is_empty(), "nothing is sent for: {why}");
    };
    // Setting the bridge up (the bootstrap, the vault's account and configuration) is its operator's.
    refused(step("bootstrap", None, None, None), "its operator's");
    refused(step("account", None, None, None), "its operator's");
    // A receipt without the block it is in; with a block that is no hash; a finality update that names one.
    refused(
        step("deposit", None, None, None),
        "names the Ethereum block",
    );
    refused(step("deposit", Some("12"), None, None), "64 hex digits");
    refused(
        step("deposit", Some(BLOCK), None, Some(BLOCK)),
        "names no child",
    );
    refused(
        step("deposit_update", Some(BLOCK), None, None),
        "names no block",
    );
    // A witness of another kind than the fact; a member nobody defined; not a step at all.
    let proofs = fixture()["proofs"].clone();
    refused(serde_json::json!({ "fact": proofs["deposit"]["fact"], "witness": proofs["deposit_update"]["witness"], "block": BLOCK }).to_string(), "not of the fact's kind");
    refused(serde_json::json!({ "fact": proofs["deposit"]["fact"], "witness": proofs["deposit"]["witness"], "block": BLOCK, "sender": "bob" }).to_string(), "not a proof step");
    refused("{}".to_string(), "not a proof step");
    // Over the size a step may have (the chain's own bound on a witness is below the host's on a proof).
    refused(
        format!("{{\"fact\":\"{}\"}}", "a".repeat(logic::MAX_STEPS_TEXT)),
        "at most 524288 bytes",
    );
    // One piece of evidence a transaction, and the chain's own bound on a witness is below the host's on a proof.
    assert!(
        ethrelay_core::MAX_WITNESS <= host::MAX_PROOF
            && ethrelay_core::MAX_WITNESS <= host::MAX_PROOFS_TOTAL
    );

    // Another app's plugin; nobody signed in.
    broker::request(
        plugin,
        "evil",
        20,
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    let out = sent();
    assert!(
        out.iter().all(|e| !e.method.starts_with("submit")),
        "{out:?}"
    );
    assert_eq!(
        out.iter()
            .find(|e| e.in_reply_to == Some(20))
            .unwrap()
            .method,
        ERROR
    );
    start("");
    let answer: Result<Vec<String>, String> = call(
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    assert!(answer.unwrap_err().starts_with("not-signed-in"));
    assert!(sent().iter().all(|e| !e.method.starts_with("submit")));
}
