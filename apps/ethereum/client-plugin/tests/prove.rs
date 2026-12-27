//! `prove`: a proof of what happened on Ethereum is published as one
//! transaction of the bridge's own action WITH ITS EVIDENCE, a step at a
//! time, each after the one before was applied; and what is not a
//! client's to publish is refused before anything is sent.
//!
//! THE EVIDENCE IS THE RELAY'S PLUGIN'S TO ATTACH (gofractally/psibase#2954):
//! it is for the relay's validator, `ethrelay+255`, which a host takes in
//! evidence from the relay's own plugin and from no other. So a step is:
//! the bridge's plugin opens a transaction, adds its one action, hands the
//! transaction to the relay's plugin with the fact and its proof
//! (`attach`), and submits. THE FAULT THESE TESTS CATCH FIRST: the
//! bridge's plugin handing the host the evidence itself (`submit_with`,
//! `tx_prove`), which every real host refuses.
//!
//! The broker's messages are delivered by hand (`rt::testing`): the test
//! sees every message the plugin sends, and answers as the host and as the
//! relay's plugin.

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

/// The next message of `method`. Whatever came with it, the bridge's
/// plugin handed the host no evidence of its own.
fn next(method: &str) -> Envelope {
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "submit_with" && e.method != "tx_prove"),
        "the bridge's plugin handed the host evidence itself: {out:?}"
    );
    one(out, method)
}

/// The claim of a fact as the relay's own code makes it: what the played
/// relay's plugin answers.
fn claim_by_the_relay(fact: &str) -> Vec<u8> {
    serde_json::from_str::<ethrelay_core::Fact>(fact)
        .unwrap()
        .commitment()
        .to_vec()
}

/// One step as the played host and the played relay's plugin saw it, up
/// to its submit.
struct Step {
    /// The bridge's own action, as it was added to the transaction.
    method: String,
    data: Vec<u8>,
    /// What the relay's plugin was handed.
    fact: String,
    witness: Vec<u8>,
    /// What the relay's plugin answered: the claim it attached.
    claim: Vec<u8>,
    /// The opener's submit, still to be answered.
    submit: Envelope,
}

/// Plays one step up to the relay's plugin being asked: the host opens
/// transaction `handle` and takes the bridge's one action. Answers the
/// action and the message to the relay's plugin (not yet answered).
fn step_asked(handle: u64) -> (String, Vec<u8>, Envelope) {
    let open = next("tx_open");
    assert_eq!(open.to, HOST);
    broker::reply(plugin, open.request, OK, psio::to_pssz(&handle));
    let add = next("tx_add");
    let added = psio::from_pssz::<args::tx_add>(&add.body).unwrap();
    assert_eq!(added.handle, handle);
    assert_eq!(added.actions.len(), 1, "one action, this service's");
    let action = added.actions.into_iter().next().unwrap();
    broker::reply(plugin, add.request, OK, Vec::new());
    // (The action is on the transaction before the relay's plugin is asked.)
    let attach = next("attach");
    assert_eq!(
        attach.to, "ethrelay",
        "the relay's plugin is asked, by its app's name"
    );
    (action.method, action.data, attach)
}

/// Plays one step up to its submit: as [`step_asked`], and then the
/// relay's plugin attaches what it was handed and answers the claim its
/// own code makes of the fact.
fn step_sent(handle: u64) -> Step {
    let (method, data, attach) = step_asked(handle);
    let asked = psio::from_pssz::<ethrelay_client_api::api::args::attach>(&attach.body).unwrap();
    assert_eq!(asked.tx, handle, "the transaction that was opened");
    let claim = claim_by_the_relay(&asked.fact);
    broker::reply(plugin, attach.request, OK, psio::to_pssz(&claim));
    let submit = next("tx_submit");
    assert_eq!(submit.to, HOST);
    assert_eq!(
        psio::from_pssz::<args::tx_submit>(&submit.body)
            .unwrap()
            .handle,
        handle
    );
    Step {
        method,
        data,
        fact: asked.fact,
        witness: asked.witness,
        claim,
        submit,
    }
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
fn a_proof_is_one_transaction_of_the_bridges_action_with_the_evidence_the_relays_plugin_attaches() {
    start("alicesmith");
    // A deposit: the receipt's proof, the Ethereum block it is in, no batch.
    broker::request(
        plugin,
        VIEW,
        11,
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    let sent_step = step_sent(71);
    assert_eq!(sent_step.method, "deposit");
    let (block, fact_json): (String, String) = psio::from_pssz(&sent_step.data).unwrap();
    assert_eq!(block, BLOCK);
    // The fact as the service will read it, and the claim the service will look for:
    // the fixture's (made by ethrelay-core's own example with the witness checked).
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fact_json).unwrap(),
        fixture()["proofs"]["deposit"]["fact"]
    );
    // THE RELAY'S PLUGIN WAS HANDED that same fact, as the action carries
    // it, and the proof as it came; the claim it attached is the fixture's.
    assert_eq!(sent_step.fact, fact_json);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&sent_step.witness).unwrap(),
        fixture()["proofs"]["deposit"]["witness"]
    );
    assert_eq!(sent_step.claim, claim_of("deposit"));
    assert_eq!(sent_step.claim.len(), 32);
    assert!(sent_step.witness.len() <= host::MAX_PROOF);
    broker::reply(
        plugin,
        sent_step.submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "ab".repeat(32),
            block: Some(Stamp {
                number: 45,
                id: String::new(),
            }),
            answers: None,
        }),
    );
    let out = sent();
    // The answer is the transaction's id.
    let ids: Vec<String> =
        psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(11)).unwrap().body).unwrap();
    assert_eq!(ids, ["ab".repeat(32)]);
    let said = &logic::proofs(&step("deposit", Some(BLOCK), None, None), None).unwrap()[0].text;
    assert!(
        said.starts_with("Deposit proof published (a proof of ")
            && said.ends_with("bytes, checked by ethrelay+255)"),
        "{said}"
    );
    // Followed: the credit comes by the bridge's events; nothing is read.
    assert!(out.iter().all(|e| !e.method.starts_with("read")), "{out:?}");
    // (An applied transaction is not dropped.)
    assert!(out.iter().all(|e| e.method != "tx_drop"), "{out:?}");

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
    let sent_step = step_sent(72);
    assert_eq!(sent_step.method, "complete");
    let (batch, block, _fact): (u64, String, String) = psio::from_pssz(&sent_step.data).unwrap();
    assert_eq!(
        (batch, block.as_str()),
        (3, BLOCK),
        "the block as the service keys it: no 0x, lower case"
    );
    assert_eq!(sent_step.claim, claim_of("completed"));
    // The chain's refusal is the caller's failure, in the service's words.
    broker::reply(
        plugin,
        sent_step.submit.request,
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
        let sent_step = step_sent(73);
        assert_eq!(sent_step.method, "relay");
        let (_fact, child): (String, Option<String>) = psio::from_pssz(&sent_step.data).unwrap();
        assert_eq!(child, None);
        assert_eq!(sent_step.claim, claim_of(name), "{name}");
        assert!(sent_step.witness.len() > 100_000 && sent_step.witness.len() <= host::MAX_PROOF);
        // A host that will not sign it refuses in its own words at the submit: the caller's failure.
        broker::reply(
            plugin,
            sent_step.submit.request,
            ERROR,
            psio::to_pssz(&"refused: a transaction with evidence is not signed here".to_string()),
        );
        let reply = sent()
            .into_iter()
            .find(|e| e.in_reply_to == Some(13))
            .unwrap();
        assert_eq!(reply.method, ERROR);
        assert!(psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .contains("evidence is not signed here"));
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
    let sent_step = step_sent(74);
    broker::reply(
        plugin,
        sent_step.submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "cd".repeat(32),
            block: Some(Stamp {
                number: 46,
                id: String::new(),
            }),
            answers: None,
        }),
    );
    let out = sent();
    assert!(out.iter().all(|e| !e.method.starts_with("read")), "{out:?}");
    let ids: Vec<String> =
        psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(14)).unwrap().body).unwrap();
    assert_eq!(ids, ["cd".repeat(32)]);
    let said = &logic::proofs(&step("deposit_update", None, None, None), None).unwrap()[0].text;
    assert!(
        said.starts_with("Ethereum finality published: slot "),
        "{said}"
    );
}

/// THE FAULTS THIS CATCHES: a transaction submitted without the evidence
/// its action needs (the relay's plugin, or the host through it, refused
/// to attach it), or with evidence for another claim than the one the
/// bridge's action will look for; and an opened transaction left open.
#[test]
fn what_the_relays_plugin_does_not_attach_is_not_published() {
    start("alicesmith");
    // THE HOST REFUSES THE RELAY'S EVIDENCE (a host that does not take an
    // app's own validator yet says so through the relay's plugin): the
    // caller's failure, in those words; the transaction is dropped, and
    // nothing is submitted.
    broker::request(
        plugin,
        VIEW,
        21,
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    let (_method, _data, attach) = step_asked(81);
    let words = "refused: \"ethrelay+255\" is not an account's name";
    broker::reply(
        plugin,
        attach.request,
        ERROR,
        psio::to_pssz(&words.to_string()),
    );
    let dropped = next("tx_drop");
    assert_eq!(
        psio::from_pssz::<args::tx_drop>(&dropped.body)
            .unwrap()
            .handle,
        81
    );
    broker::reply(plugin, dropped.request, OK, Vec::new());
    let out = sent();
    assert!(out.iter().all(|e| e.method != "tx_submit"), "{out:?}");
    let reply = out.iter().find(|e| e.in_reply_to == Some(21)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(
        psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .contains("is not an account's name"),
        "the host's own words reach the caller"
    );

    // THE RELAY'S PLUGIN ANSWERS ANOTHER CLAIM than this fact's: what it
    // attached is not what the bridge's action will look for. Dropped.
    broker::request(
        plugin,
        VIEW,
        22,
        "prove",
        psio::to_pssz(&(step("deposit", Some(BLOCK), None, None),)),
    );
    let (_method, _data, attach) = step_asked(82);
    broker::reply(plugin, attach.request, OK, psio::to_pssz(&vec![7u8; 32]));
    let dropped = next("tx_drop");
    broker::reply(plugin, dropped.request, OK, Vec::new());
    let out = sent();
    assert!(out.iter().all(|e| e.method != "tx_submit"), "{out:?}");
    let reply = out.iter().find(|e| e.in_reply_to == Some(22)).unwrap();
    assert_eq!(reply.method, ERROR);
    assert!(psio::from_pssz::<String>(&reply.body)
        .unwrap()
        .contains("a claim that is not this fact's"));

    // The first of two steps is not attached: nothing was published, and
    // the second is never begun.
    let two = format!(
        "[{},{}]",
        step("deposit_update", None, None, None),
        step("deposit", Some(BLOCK), None, None)
    );
    broker::request(plugin, VIEW, 23, "prove", psio::to_pssz(&(two,)));
    let (method, _data, attach) = step_asked(83);
    assert_eq!(method, "relay");
    broker::reply(
        plugin,
        attach.request,
        ERROR,
        psio::to_pssz(&"this is not a witness of the relay's: no".to_string()),
    );
    let dropped = next("tx_drop");
    broker::reply(plugin, dropped.request, OK, Vec::new());
    let out = sent();
    assert!(
        out.iter()
            .all(|e| e.method != "tx_open" && e.method != "tx_submit"),
        "{out:?}"
    );
    let reply = out.iter().find(|e| e.in_reply_to == Some(23)).unwrap();
    assert_eq!(reply.method, ERROR);
    let words = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(
        words.contains(
            "step 1 of 2: this is not a witness of the relay's: no; nothing was published"
        ),
        "{words}"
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
        out.iter().filter(|e| e.method == "tx_open").count(),
        1,
        "the second waits for the first"
    );
    // (Put back for the step's own reading: one transaction was opened.)
    let open = one(out, "tx_open");
    broker::reply(plugin, open.request, OK, psio::to_pssz(&91u64));
    let add = next("tx_add");
    let added = psio::from_pssz::<args::tx_add>(&add.body).unwrap();
    assert_eq!(
        (added.handle, added.actions[0].method.as_str()),
        (91, "relay")
    );
    broker::reply(plugin, add.request, OK, Vec::new());
    let attach = next("attach");
    let asked = psio::from_pssz::<ethrelay_client_api::api::args::attach>(&attach.body).unwrap();
    assert_eq!(asked.tx, 91);
    assert_eq!(claim_by_the_relay(&asked.fact), claim_of("deposit_update"));
    broker::reply(
        plugin,
        attach.request,
        OK,
        psio::to_pssz(&claim_by_the_relay(&asked.fact)),
    );
    let out = sent();
    assert!(
        out.iter().all(|e| e.method != "tx_open"),
        "the second is not begun before the first was applied: {out:?}"
    );
    let submit = one(out, "tx_submit");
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
            answers: None,
        }),
    );
    let second = step_sent(92);
    assert_eq!(
        (second.method.as_str(), &second.claim),
        ("deposit", &claim_of("deposit"))
    );
    // The chain refuses the second: the failure says where it stopped and what was published.
    broker::reply(
        plugin,
        second.submit.request,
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
        let sent_step = step_sent(block as u64);
        broker::reply(
            plugin,
            sent_step.submit.request,
            OK,
            psio::to_pssz(&host::Applied {
                id: format!("{block:064x}"),
                block: Some(Stamp {
                    number: block,
                    id: String::new(),
                }),
                answers: None,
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
    let said =
        &logic::proofs(&step("completed", Some(BLOCK), Some(0), None), None).unwrap()[0].text;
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
        out.iter()
            .all(|e| !e.method.starts_with("submit") && !e.method.starts_with("tx_")),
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
    assert!(sent()
        .iter()
        .all(|e| !e.method.starts_with("submit") && !e.method.starts_with("tx_")));
}

/// What the node answers a read of the bridge: one bound to `vault` (hex
/// digits; none: a bridge that is not set up).
fn bridge_says(vault: Option<&str>) -> Vec<u8> {
    let members = match vault {
        None => r#""bridge":null,"coins":[],"batches":[]"#.to_string(),
        Some(vault) => format!(
            r#""bridge":{{"chainId":1337,"vault":"{vault}","paused":false,"feeBps":10,"publisherBps":5000,"withdrawalFee":1000,"batchSize":3,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":null}},"coins":[{{"token":7,"contract":"{eth}","decimals":18,"places":8,"reserve":0,"locked":0}}],"batches":[]"#,
            a = "11".repeat(20),
            b = "22".repeat(20),
            c = "33".repeat(20),
            eth = "00".repeat(20),
        ),
    };
    psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
        body: format!(r#"{{"data":{{{members}}}}}"#).into_bytes(),
        block: Some(Stamp {
            number: 41,
            id: String::new(),
        }),
    })
}

/// `prove` asked with `steps` by this app's own view, where the plugin
/// holds nothing of the bridge: it reads the bridge once (a step may be a
/// coin's registration, which is held to the vault), and is answered
/// `bridge`. Answers the request.
fn prove_reading(request: u64, steps: String, bridge: Vec<u8>) {
    broker::request(plugin, VIEW, request, "prove", psio::to_pssz(&(steps,)));
    let read = next("read");
    let asked = psio::from_pssz::<args::read>(&read.body).unwrap();
    assert!(
        String::from_utf8(asked.request.body)
            .unwrap()
            .contains("bridge {"),
        "the bridge is what is read"
    );
    broker::reply(plugin, read.request, OK, bridge);
}

/// The call's refusal, with nothing else sent.
fn refused_unsent(request: u64, why: &str) {
    let out = sent();
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(request))
        .expect("a reply");
    assert_eq!(reply.method, ERROR, "{out:?}");
    let words = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(words.contains(why), "{words}");
    assert!(
        out.iter().all(|e| !e.method.starts_with("tx_")
            && !e.method.starts_with("submit")
            && e.method != "attach"),
        "nothing is sent for it: {out:?}"
    );
}

/// THE VAULT'S REGISTRATION OF A COIN is published as the service's
/// `register`, which makes the coin's token: a receipt's step whose event
/// is `Registered`. Anybody can deploy a contract that emits that very
/// event, so the step is published ONLY WHERE THE EVENT IS THE VAULT'S
/// OWN, by the vault the bridge is bound to.
///
/// The faults this catches: a registration published as a deposit (the
/// service refuses it, and the coin never has a token); a `register`
/// published for an event of another contract than the vault (the
/// transaction would be sent and paid for to be refused on the chain),
/// or with the vault taken from the step itself.
#[test]
fn a_coins_registration_is_published_as_register_only_where_the_event_is_the_vaults_own() {
    start("alicesmith");
    let vault = fixture()["evm"]["vault"].as_str().unwrap().to_string();
    let registered = step("registered_coin", Some(BLOCK), None, None);
    assert!(logic::may_register(&registered));
    assert!(!logic::may_register(&step(
        "deposit_update",
        None,
        None,
        None
    )));

    // THE VAULT'S OWN EVENT: one transaction of `register`, with the
    // evidence the relay's plugin attaches.
    prove_reading(31, registered.clone(), bridge_says(Some(&vault)));
    let sent_step = step_sent(81);
    assert_eq!(sent_step.method, "register");
    let (block, fact_json): (String, String) = psio::from_pssz(&sent_step.data).unwrap();
    assert_eq!(block, BLOCK);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fact_json).unwrap(),
        fixture()["proofs"]["registered_coin"]["fact"]
    );
    assert_eq!(sent_step.fact, fact_json);
    assert_eq!(sent_step.claim, claim_of("registered_coin"));
    broker::reply(
        plugin,
        sent_step.submit.request,
        OK,
        psio::to_pssz(&host::Applied {
            id: "cd".repeat(32),
            block: Some(Stamp {
                number: 46,
                id: String::new(),
            }),
            answers: None,
        }),
    );
    let out = sent();
    let ids: Vec<String> =
        psio::from_pssz(&out.iter().find(|e| e.in_reply_to == Some(31)).unwrap().body).unwrap();
    assert_eq!(ids, ["cd".repeat(32)]);
    let vault_bytes: [u8; 20] = logic::bytes_of(&vault).unwrap().try_into().unwrap();
    let coin = fixture()["evm"]["coins"][0]["contract"]
        .as_str()
        .unwrap()
        .to_string();
    let said = &logic::proofs(&registered, Some(&vault_bytes)).unwrap()[0].text;
    assert!(
        said.starts_with(&format!(
            "The vault's registration of the coin at 0x{coin} published (a proof of "
        )),
        "{said}"
    );
    // The other coin's, and both in one call: a step each, in order.
    let both = format!(
        "[{},{}]",
        step("registered_tether", Some(BLOCK), None, None),
        step("deposit_coin", Some(BLOCK), None, None)
    );
    let proofs = logic::proofs(&both, Some(&vault_bytes)).unwrap();
    assert_eq!(
        proofs.iter().map(|p| p.method).collect::<Vec<_>>(),
        ["register", "deposit"],
        "a deposit of a coin is a deposit still"
    );

    // THE SAME EVENT OF ANOTHER CONTRACT: refused before anything is sent.
    let mut forged: serde_json::Value = serde_json::from_str(&registered).unwrap();
    forged["fact"]["fact"]["address"] = serde_json::json!("c0".repeat(20));
    assert!(logic::may_register(&forged.to_string()));
    prove_reading(32, forged.to_string(), bridge_says(Some(&vault)));
    refused_unsent(32, "not the vault's registration of a coin");
    // (And among other steps: none of them is sent.)
    let among = format!("[{},{}]", step("deposit", Some(BLOCK), None, None), forged);
    prove_reading(33, among, bridge_says(Some(&vault)));
    refused_unsent(
        33,
        "step 2 of 2: this is not the vault's registration of a coin",
    );
    // THE VAULT IS THE ONE THE BRIDGE IS BOUND TO, not one the step names:
    // the true event of that vault is nothing to a bridge of another.
    prove_reading(34, registered.clone(), bridge_says(Some(&"ab".repeat(20))));
    refused_unsent(34, "not the vault's registration of a coin");
    // A bridge that is not set up has no vault to hold it to.
    prove_reading(35, registered.clone(), bridge_says(None));
    refused_unsent(35, "the bridge is not set up here");
    // (With no vault given, the rule itself refuses too.)
    assert!(logic::proofs(&registered, None).is_err());
    assert!(logic::proofs(&forged.to_string(), Some(&vault_bytes)).is_err());
}
