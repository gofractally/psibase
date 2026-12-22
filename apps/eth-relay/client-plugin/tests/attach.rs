//! `attach`: the relay's plugin puts the proof of a fact on a transaction
//! another app's plugin opened, for the relay's own validator, and adds
//! no action (gofractally/psibase#2954).
//!
//! The broker's messages are delivered by hand (`rt::testing`): the test
//! sees every message the plugin sends, and answers as the host. The
//! facts and witnesses are the checked-in test evidence's, whose claims
//! `ethrelay-core`'s own example made with each witness checked.

use ethrelay_client_plugin::__dispatcher as plugin;
use ethrelay_client_plugin::{claim_of, MAX_FACT};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;

/// Who asks in these tests: another app's plugin (the Ethereum bridge's),
/// which opened the transaction.
const BRIDGE: &str = "eth";

/// What the plugin sent, without the runtime's own word to the host that
/// its state changed.
fn sent() -> Vec<Envelope> {
    broker::tick();
    broker::sent()
        .into_iter()
        .filter(|e| !(e.to == HOST && e.method == "card_changed"))
        .collect()
}

/// A new client with an account signed in. (What the plugin asks for at
/// its start, its subscription to the relay's events, is not these
/// tests' matter: it is taken away unanswered.)
fn start() {
    broker::reset();
    ethrelay_client_plugin::reset();
    broker::login(plugin, "alicesmith", "ethrelay", "c0ffee");
    let _ = sent();
}

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("../../core/fixtures/relay-fixture.json")).unwrap()
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A proof of the test evidence: its fact as text, its witness as bytes,
/// and the claim the evidence's generator recorded for it.
fn proof(name: &str) -> (String, Vec<u8>, Vec<u8>) {
    let proof = &fixture()["proofs"][name];
    (
        proof["fact"].to_string(),
        proof["witness"].to_string().into_bytes(),
        bytes(proof["claim"].as_str().unwrap()),
    )
}

/// `attach`, asked by the bridge's plugin as request `request`.
fn ask(request: u64, tx: u64, fact: &str, witness: &[u8]) {
    broker::request(
        plugin,
        BRIDGE,
        request,
        "attach",
        psio::to_pssz(&(tx, fact.to_string(), witness.to_vec())),
    );
}

/// What the caller was answered: the claim, or the failure's words.
fn answered(out: &[Envelope], request: u64) -> Result<Vec<u8>, String> {
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(request))
        .unwrap_or_else(|| panic!("no answer to {request} in {out:?}"));
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<Vec<u8>>(&reply.body).unwrap())
}

/// THE FAULTS THIS CATCHES: evidence attached for another account than
/// the relay's validator, with another claim than the fact's commitment,
/// or with the proof rewritten on the way; an action added, or anything
/// submitted, by a plugin that was only asked to attach; the caller
/// answered before the host took the evidence.
#[test]
fn the_proof_goes_on_the_callers_transaction_for_the_relays_validator_and_no_action_is_added() {
    start();
    let (fact, witness, claim) = proof("deposit");
    ask(5, 77, &fact, &witness);
    let out = sent();
    assert!(
        out.iter().all(|e| e.in_reply_to != Some(5)),
        "not answered before the host took it: {out:?}"
    );
    // ONE message to the host, and it is the evidence: no action is
    // added, nothing is opened, submitted or read.
    let to_host: Vec<&Envelope> = out.iter().filter(|e| e.to == HOST).collect();
    assert_eq!(to_host.len(), 1, "{out:?}");
    let prove = to_host[0];
    assert_eq!(prove.method, "tx_prove");
    let asked = psio::from_pssz::<args::tx_prove>(&prove.body).unwrap();
    assert_eq!(asked.handle, 77, "the transaction that was handed over");
    assert_eq!(asked.evidence.len(), 1);
    let piece = &asked.evidence[0];
    assert_eq!(piece.verify_service, "ethrelay+255");
    assert_eq!(piece.verify_service, ethrelay_client_plugin::api::VALIDATOR);
    assert_eq!(piece.claim, claim);
    assert_eq!(piece.claim.len(), 32);
    assert_eq!(piece.proof, witness, "the proof as it was handed over");
    assert!(host::evidence_out_of_bounds(&asked.evidence).is_none());
    // The host took it: the caller is answered the claim that was attached.
    broker::reply(plugin, prove.request, OK, Vec::new());
    let out = sent();
    assert_eq!(answered(&out, 5).unwrap(), claim);
    assert!(out.iter().all(|e| e.to != HOST), "{out:?}");
}

/// THE FAULT THIS CATCHES: a claim made by other code than the relay's
/// own, so that the action that looks for it never finds it.
#[test]
fn the_claim_is_the_facts_commitment_for_every_kind_of_proof() {
    let proofs = fixture()["proofs"].clone();
    let names: Vec<String> = proofs.as_object().unwrap().keys().cloned().collect();
    assert!(names.len() >= 5, "{names:?}");
    let mut kinds = std::collections::BTreeSet::new();
    for name in &names {
        let (fact, witness, claim) = proof(name);
        assert_eq!(claim_of(&fact, &witness).unwrap(), claim, "{name}");
        kinds.insert(proofs[name]["fact"]["kind"].as_str().unwrap().to_string());
    }
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["Account", "Bootstrap", "Receipt", "Update"]
    );
    // The fifth kind, a block's header, has no recorded claim among the
    // test evidence: its fact is read from the evidence's own header by
    // the relay's reader, and is the block the evidence names.
    let block = &fixture()["evm"]["deposit"]["block"];
    let header = block["header"].as_str().unwrap().to_string();
    let read = ethrelay_core::execution_header(&header).unwrap();
    assert_eq!(read.block_hash, block["hash"].as_str().unwrap());
    let fact = ethrelay_core::Fact::Header(read);
    let witness = ethrelay_core::Witness::Header(header);
    assert_eq!(
        claim_of(
            &serde_json::to_string(&fact).unwrap(),
            &serde_json::to_vec(&witness).unwrap()
        )
        .unwrap(),
        fact.commitment().to_vec()
    );
}

/// THE FAULT THIS CATCHES: the host's refusal swallowed, or told in other
/// words, so that the caller submits a transaction without its evidence.
#[test]
fn the_hosts_refusal_is_the_callers_failure_in_the_hosts_words() {
    start();
    let (fact, witness, _claim) = proof("deposit");
    ask(6, 78, &fact, &witness);
    let prove = sent()
        .into_iter()
        .find(|e| e.method == "tx_prove")
        .expect("the evidence");
    let words =
        "refused: this transaction is not yours to attach evidence to: its opener did not ask you";
    broker::reply(
        plugin,
        prove.request,
        ERROR,
        psio::to_pssz(&words.to_string()),
    );
    let out = sent();
    assert!(answered(&out, 6)
        .unwrap_err()
        .contains("its opener did not ask you"));
    assert!(out.iter().all(|e| e.to != HOST), "{out:?}");
}

/// THE FAULT THIS CATCHES: the host asked to attach what is not the
/// relay's to stand behind, or what its validator could never read.
#[test]
fn what_is_not_the_relays_is_refused_before_the_host_is_asked() {
    start();
    let (fact, witness, _claim) = proof("deposit");
    let (_update, update_witness, _) = proof("deposit_update");
    let refused = |fact: &str, witness: &[u8], why: &str| {
        assert!(
            claim_of(fact, witness).unwrap_err().text().contains(why),
            "{why}"
        );
        ask(9, 79, fact, witness);
        let out = sent();
        let words = answered(&out, 9).unwrap_err();
        assert!(words.contains(why), "{words}");
        assert!(
            out.iter().all(|e| e.to != HOST),
            "the host is asked nothing for: {why}"
        );
    };
    // Not a fact; a fact with a member nobody defined; a kind there is not.
    refused("{}", &witness, "not a fact of the relay's");
    refused("deposit", &witness, "not a fact of the relay's");
    let mut more: serde_json::Value = serde_json::from_str(&fact).unwrap();
    more["fact"]["sender"] = "bob".into();
    refused(&more.to_string(), &witness, "not a fact of the relay's");
    let mut other: serde_json::Value = serde_json::from_str(&fact).unwrap();
    other["kind"] = "Balance".into();
    refused(&other.to_string(), &witness, "not a fact of the relay's");
    // Not a witness; a witness of another kind than the fact.
    refused(&fact, b"{}", "not a witness of the relay's");
    refused(&fact, &[0xff, 0xfe], "not a witness of the relay's");
    refused(&fact, &update_witness, "not of the fact's kind");
    // Over the bounds: each said before anything is read.
    let long = format!("{{\"kind\":\"{}\"}}", "a".repeat(MAX_FACT));
    refused(&long, &witness, "a fact is at most 32768 bytes");
    let large = vec![b' '; ethrelay_core::MAX_WITNESS + 1];
    refused(&fact, &large, "a witness is at most 196608 bytes");
    // (The relay's bound on a witness is within the host's on a proof.)
    assert!(ethrelay_core::MAX_WITNESS <= host::MAX_PROOF);
}
