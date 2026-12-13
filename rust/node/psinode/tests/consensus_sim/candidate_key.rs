//! The proof that a node holds a block key, for the account that
//! registers the key as a candidate (`POST /native/admin/keys/prove`,
//! `psinode::producer::prove_candidate_key`): the digest and the proof
//! are as doc/consensus/vectors/candidate-key.json has them, and the
//! verify service `VerifyK1` takes the proof.

use crate::harness::*;
use psibase::{Claim, ConsensusData};
use psinode_prover::{PrivateKey, SoftwareProver};
use std::path::PathBuf;
use std::sync::Arc;

const VECTOR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../doc/consensus/vectors/candidate-key.json"
);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A fixed test key (secp256k1), signing for `verify-k1`.
fn test_key() -> ([u8; 32], SoftwareProver) {
    let mut secret = [0u8; 32];
    for (i, byte) in secret.iter_mut().enumerate() {
        *byte = 0x21 + i as u8;
    }
    let key = PrivateKey::from_secret(psibase::KeyType::Secp256k1, &secret, true).unwrap();
    (
        secret,
        SoftwareProver::with_key(psibase::VERIFY_K1, key).unwrap(),
    )
}

/// `VerifyK1.wasm` of the C++ build `PSINODE_CPP_BUILD` names (ctest sets
/// it). Without it the part of the test that runs the service is left
/// out, unless `PSINODE_REQUIRE=1`.
fn verify_k1() -> Option<Vec<u8>> {
    let required = std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1");
    let Some(build) = std::env::var_os("PSINODE_CPP_BUILD") else {
        assert!(!required, "PSINODE_REQUIRE=1: PSINODE_CPP_BUILD is not set");
        return None;
    };
    let file = PathBuf::from(build).join("VerifyK1.wasm");
    match std::fs::read(&file) {
        Ok(code) => Some(code),
        Err(e) => {
            assert!(!required, "PSINODE_REQUIRE=1: {}: {e}", file.display());
            None
        }
    }
}

/// `POST /native/admin/keys/prove`: what the node answers to a body, by
/// the body.
#[test]
fn the_answer_to_a_request_for_a_proof_by_its_body() {
    let (_secret, prover) = test_key();
    let claim = serde_json::to_value(
        serde_json::from_str::<serde_json::Value>(&psio::to_ijson(&prover.claim())).unwrap(),
    )
    .unwrap();
    let answer = |body: &str| psinode::producer::prove_key_answer(&prover, body.as_bytes());
    let refused = |body: serde_json::Value| answer(&body.to_string()).unwrap_err();
    let json = |v: serde_json::Value| v;

    // The request.
    let good = json(serde_json::json!({"account": "alice", "claim": claim}));
    let reply: serde_json::Value =
        serde_json::from_slice(&answer(&good.to_string()).unwrap()).unwrap();
    assert_eq!(reply["account"], "alice");
    assert_eq!(reply["claim"], claim);
    assert!(reply["proof"].is_string() && reply["digest"].is_string());
    // digest, proof and the claim's rawData are upper-case hex
    // (http-endpoints.md, keys/prove)
    let upper_hex = |text: &str| {
        !text.is_empty()
            && text.len() % 2 == 0
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    };
    for (name, value) in [
        ("digest", &reply["digest"]),
        ("proof", &reply["proof"]),
        ("rawData", &reply["claim"]["rawData"]),
    ] {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("{name} is not a string: {reply}"));
        assert!(upper_hex(text), "{name} is not upper-case hex: {text}");
        assert!(
            text.bytes().any(|b| b.is_ascii_uppercase()),
            "{name} has no letter to tell the case by: {text}"
        );
    }
    assert_eq!(reply["digest"].as_str().unwrap().len(), 64);
    // A member the request does not have is passed over.
    let extra =
        json(serde_json::json!({"account": "alice", "claim": claim, "more": [1, {"x": null}]}));
    let with_extra: serde_json::Value =
        serde_json::from_slice(&answer(&extra.to_string()).unwrap()).unwrap();
    assert_eq!(with_extra["digest"], reply["digest"]);

    // A member that is not there.
    assert_eq!(
        refused(serde_json::json!({"account": "alice"})),
        (400, "missing required member \"claim\"".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"claim": claim})),
        (400, "missing required member \"account\"".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({})),
        (400, "missing required member \"account\"".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": {"rawData": claim["rawData"]}})),
        (400, "missing required member \"service\"".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": {"service": claim["service"]}})),
        (400, "missing required member \"rawData\"".to_string())
    );
    // A member that is not of its type.
    assert_eq!(
        refused(serde_json::json!({"account": 7, "claim": claim})),
        (400, "member \"account\" is not a string".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": null, "claim": claim})),
        (400, "member \"account\" is not a string".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "Not A Name", "claim": claim})),
        (400, "member \"account\" is not an account name".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "", "claim": claim})),
        (400, "member \"account\" is not an account name".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": "x"})),
        (400, "member \"claim\" is not an object".to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": null})),
        (400, "member \"claim\" is not an object".to_string())
    );
    assert_eq!(
        refused(
            serde_json::json!({"account": "alice", "claim": {"service": 1, "rawData": claim["rawData"]}})
        ),
        (400, "member \"service\" is not a string".to_string())
    );
    assert_eq!(
        refused(
            serde_json::json!({"account": "alice", "claim": {"service": claim["service"], "rawData": [1, 2]}})
        ),
        (400, "member \"rawData\" is not a string".to_string())
    );
    let (status, _) = refused(
        serde_json::json!({"account": "alice", "claim": {"service": claim["service"], "rawData": "xyz"}}),
    );
    assert_eq!(status, 400, "rawData that is not hex");
    // Not JSON, and JSON that is not an object.
    for body in ["", "not json", "{\"account\": \"alice\"", "\u{0}"] {
        let (status, text) = answer(body).unwrap_err();
        assert_eq!(status, 400, "{body:?}");
        assert!(text.starts_with("the body is not JSON"), "{body:?}: {text}");
    }
    assert_eq!(
        psinode::producer::prove_key_answer(&prover, &[0xff, 0xfe])
            .unwrap_err()
            .0,
        400
    );
    assert_eq!(
        answer("[]").unwrap_err(),
        (400, "the body is not a JSON object".to_string())
    );
    assert_eq!(
        answer("7").unwrap_err(),
        (400, "the body is not a JSON object".to_string())
    );

    // The request, for a key the node does not hold: this alone is 404.
    let other = SoftwareProver::generate(psibase::VERIFY_K1)
        .unwrap()
        .claim();
    let other: serde_json::Value = serde_json::from_str(&psio::to_ijson(&other)).unwrap();
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": other})),
        (404, psinode::producer::NO_KEY_FOR_CLAIM.to_string())
    );
    assert_eq!(
        refused(serde_json::json!({"account": "alice", "claim": {"service": "", "rawData": ""}})),
        (404, psinode::producer::NO_KEY_FOR_CLAIM.to_string())
    );
}

#[test]
fn the_proof_of_a_candidate_key_is_as_the_vector_says_and_verify_k1_takes_it() {
    let (secret, prover) = test_key();
    let claim = prover.claim();
    let alice = account("alice");
    let (digest, proof) = psinode::producer::prove_candidate_key(&prover, alice, &claim)
        .unwrap()
        .expect("the node holds the key");

    // The digest: the tag, the account as 8 bytes least significant
    // first, the PSSZ of the claim.
    let mut preimage = b"psibase:candidate-key:v1".to_vec();
    preimage.extend_from_slice(&alice.value.to_le_bytes());
    preimage.extend_from_slice(&psio::to_pssz(&claim));
    assert_eq!(preimage, psibase::candidate_key_preimage(alice, &claim));
    assert_eq!(digest, psibase::sha256(&preimage));
    assert_eq!(digest, psibase::candidate_key_digest(alice, &claim));
    // The signature of this key is the same every time.
    let again = psinode::producer::prove_candidate_key(&prover, alice, &claim)
        .unwrap()
        .unwrap();
    assert_eq!(again, (digest, proof.clone()));
    // A key the prover does not hold, and a claim that names no service.
    let other = SoftwareProver::generate(psibase::VERIFY_K1)
        .unwrap()
        .claim();
    assert_eq!(
        psinode::producer::prove_candidate_key(&prover, alice, &other).unwrap(),
        None
    );
    assert_eq!(
        psinode::producer::prove_candidate_key(&prover, alice, &Claim::default()).unwrap(),
        None
    );
    let none = psinode_prover::CompoundProver::new();
    assert_eq!(
        psinode::producer::prove_candidate_key(&none, alice, &claim).unwrap(),
        None
    );

    // The vector.
    let file = serde_json::json!({
        "definition": "The proof that a node holds a block key, for the account that registers the key as a candidate: POST /native/admin/keys/prove of the Rust node.",
        "note": [
            "digest = SHA-256(tag ‖ account ‖ claimPacked): `tag` is ASCII with no terminator, `account` is the account's number as 8 bytes, least significant first (`accountBytes`), `claimPacked` is the PSSZ of the claim {service, rawData}.",
            "`proof` is the signature of `digest` by the key of the claim, in the form the claim's verify service takes: its verify action accepts (digest, claim, proof).",
            "`secretKey` is a test key (secp256k1, the 32 bytes of the scalar); its public key, compressed, as a DER SubjectPublicKeyInfo, is the claim's rawData. The signature is deterministic (RFC 6979), so `proof` is the proof of this key for this digest.",
            "All bytes are hex.",
        ],
        "tag": "psibase:candidate-key:v1",
        "account": alice.to_string(),
        "accountBytes": hex(&alice.value.to_le_bytes()),
        "claim": {"service": claim.service.to_string(), "rawData": hex(&claim.rawData)},
        "claimPacked": hex(&psio::to_pssz(&claim)),
        "preimage": hex(&preimage),
        "digest": hex(digest.as_ref()),
        "secretKey": hex(&secret),
        "proof": hex(&proof),
    });
    if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
        std::fs::write(VECTOR, serde_json::to_string_pretty(&file).unwrap() + "\n").unwrap();
    }
    let stored: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(VECTOR).expect("the vector")).unwrap();
    assert_eq!(stored, file);

    // The service: a chain whose producer has the claim, so that the
    // chain's verify services have `verify-k1` with the code of the
    // build. What verifies a producer's signature there is asked for the
    // digest, the claim and the proof.
    let Some(code) = verify_k1() else {
        eprintln!("VerifyK1.wasm is not there (PSINODE_CPP_BUILD): the service was not run");
        return;
    };
    let mut sim = Sim::new(seed_or(601));
    sim.add("a");
    sim.boot(0, &cft(&["a"]));
    sim.with_node(0, |node| {
        let keys = psinode_prover::CompoundProver::new();
        keys.add(Arc::new(test_key().1));
        node.set_prover(Arc::new(keys));
    });
    sim.run_for(secs(3));
    sim.set_verify(0, "verify-k1", code);
    let there = sim.run_until(secs(30), millis(100), |sim| {
        let state = sim.node(0).chain.get_head_state();
        state.next_producers.is_none()
            && state
                .producers
                .consensus
                .services
                .iter()
                .any(|s| s.codeNum == psibase::VERIFY_K1)
    });
    assert!(there, "{}", sim.describe());
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    sim.set_producers(
        0,
        &ConsensusData::CftConsensus(psibase::CftConsensus {
            producers: vec![psibase::Producer {
                name: account("a"),
                auth: claim.clone(),
                finality: None,
            }],
        }),
    );
    let keyed = sim.run_until(secs(30), millis(100), |sim| {
        let state = sim.node(0).chain.get_head_state();
        state.next_producers.is_none()
            && state.producers.get_claim(account("a")).as_ref() == Some(&claim)
    });
    assert!(keyed, "{}", sim.describe());
    // (blocks signed with the key are taken)
    sim.assert_progress(secs(10), 2);
    let chain = &sim.node(0).chain;
    chain
        .verify_at_head(&preimage, account("a"), &claim, &proof)
        .expect("VerifyK1 takes the proof");
    // The proof is for this account and this claim: for another account
    // the digest is another, and the service refuses.
    let for_bob = psibase::candidate_key_preimage(account("bob"), &claim);
    assert!(chain
        .verify_at_head(&for_bob, account("a"), &claim, &proof)
        .is_err());
    let mut changed = proof.clone();
    changed[10] ^= 1;
    assert!(chain
        .verify_at_head(&preimage, account("a"), &claim, &changed)
        .is_err());
}
