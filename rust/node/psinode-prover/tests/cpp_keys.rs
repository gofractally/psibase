//! Keys as the C++ node reads and writes them, from the record of
//! `capture/prover_check.py` (`fixtures/keys.json`,
//! `fixtures/prover-check.json`): what the reference `psinode` 0.29.0 did
//! with each key, which the script compared with this crate through
//! `prover-tool` when it ran. These tests hold the library to the same
//! answers without a node.

use psibase::{AccountNumber, Claim};
use psinode_prover::{prover_from_key_option, HeldKey, Prover, SoftwareProver};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn json(name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(fixtures().join(name)).unwrap()).unwrap()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A key as the node answered it: the type by its name, and the public
/// half. (The record calls the answer `claim`, as the node written in C++
/// does. It is a key: nothing in it is a chain's.)
fn key(v: &serde_json::Value) -> HeldKey {
    HeldKey {
        service: AccountNumber::from_exact(v["service"].as_str().unwrap()).unwrap(),
        rawData: unhex(v["rawData"].as_str().unwrap()),
    }
}

/// Every `key = {...}` line the node wrote to its config file (for keys it
/// generated and for keys this crate wrote and the node loaded): the
/// `--key` reader gives the key the node answered, the same line is
/// written back, and the key signs for a claim that holds it.
#[test]
fn config_lines_written_by_the_node() {
    let keys = json("keys.json");
    let vectors = keys["config_vectors"].as_array().unwrap();
    // 12 keys the node was given and the 2 it generated and wrote: the key
    // it answers a verify-r1 request with is the vault's, which has no line.
    assert!(vectors.len() >= 14);
    let mut compressed = 0;
    for v in vectors {
        let line = v["line"].as_str().unwrap();
        let expected = key(&v["claim"]);
        let prover = prover_from_key_option(line).unwrap();
        assert_eq!(prover.key(), expected, "{line}");
        assert_eq!(
            psio::json::encode::<psio::json::IJson, _>(&prover.claim_key()),
            line,
            "the line written back"
        );
        let mut keys = Vec::new();
        prover.get_keys(&mut keys);
        assert_eq!(keys, std::slice::from_ref(&expected));
        let mut claim_keys = Vec::new();
        prover.get_claim_keys(&mut claim_keys);
        assert_eq!(claim_keys.len(), 1);
        let claim = Claim {
            verifier: psibase::sha256(b"a checker's code"),
            rawData: expected.rawData.clone(),
        };
        let signature = prover.prove(b"some data", &claim).unwrap();
        assert_eq!(
            psinode_prover::verify(&expected.rawData, b"some data", &signature),
            Ok(())
        );
        if v["origin"] == "node generated" {
            // generateKey calls setCompressedKey
            assert!(prover.private_key().compressed());
            compressed += 1;
        }
    }
    assert_eq!(
        compressed, 2,
        "one generated key for verify-k1 and one for verify-br1 (verify-r1: the vault's key, never in the config file)"
    );
}

/// The unusual and malformed encodings: this crate takes what the node
/// took and gives the same key, except for four that it refuses on
/// purpose (NOTES.md, "Keys the C++ node loads and this crate refuses").
#[test]
fn key_encodings_the_node_was_given() {
    const REFUSED_ON_PURPOSE: [&str; 4] = [
        "key encoding: SEC1 with the public key of another key",
        "key encoding: PKCS #8 with the public key of another key",
        "key encoding: SEC1 with a hybrid point",
        "key encoding: PKCS #8 with trailing bytes",
    ];
    let record = json("prover-check.json");
    let mut seen = 0;
    let mut differences = Vec::new();
    for entry in record["results"].as_array().unwrap() {
        let name = entry["check"].as_str().unwrap();
        if !name.starts_with("key encoding: ") {
            continue;
        }
        seen += 1;
        let der = unhex(entry["der"].as_str().unwrap());
        let node_accepts = entry["node_accepts"].as_bool().unwrap();
        let ours = SoftwareProver::from_der(psibase::VERIFY_K1, &der);
        if REFUSED_ON_PURPOSE.contains(&name) {
            assert!(node_accepts, "{name}: the node took it");
            assert!(ours.is_err(), "{name}");
            differences.push(name);
            continue;
        }
        assert_eq!(ours.is_ok(), node_accepts, "{name}");
        if let Ok(prover) = ours {
            let node: serde_json::Value =
                serde_json::from_str(entry["node"].as_str().unwrap()).unwrap();
            assert_eq!(prover.key(), key(&node), "{name}");
        }
    }
    assert_eq!(seen, 17);
    assert_eq!(differences.len(), 4);
}

/// The run that made the fixtures had no failed check, and covered what
/// the tests above cannot repeat without a node: transactions signed here
/// and applied by the C++ node.
#[test]
fn the_recorded_run_passed() {
    let record = json("prover-check.json");
    assert_eq!(record["failed"], 0);
    let results = record["results"].as_array().unwrap();
    let count = |prefix: &str, ok: bool| {
        results
            .iter()
            .filter(|r| r["check"].as_str().unwrap().starts_with(prefix) && r["ok"] == ok)
            .count()
    };
    assert!(count("Rust-signed transaction applied", true) >= 30);
    assert!(count("the high-S twin is refused by the node and by Rust", true) >= 6);
    assert!(
        count(
            "a flipped bit in r is refused by the node and by Rust",
            true
        ) >= 6
    );
    assert_eq!(count("Rust-signed transaction applied", false), 0);
}

/// WIF: the vectors every implementation is tested against
/// (`libraries/psibase/common/tests/wif-vectors.json`). A key read from WIF
/// has its public key in the form the string asks for.
#[test]
fn wif_vectors() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../libraries/psibase/common/tests/wif-vectors.json");
    let vectors: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let valid = vectors["valid"].as_array().unwrap();
    assert!(valid.len() >= 12);
    for v in valid {
        let wif = v["wif"].as_str().unwrap();
        let compressed = v["compressed"].as_bool().unwrap();
        let prover = prover_from_key_option(wif).unwrap();
        let point = unhex(
            v[if compressed {
                "publicKeyCompressed"
            } else {
                "publicKeyUncompressed"
            }]
            .as_str()
            .unwrap(),
        );
        let expected = psinode_prover::spki_from_point(psibase::KeyType::Secp256k1, &point);
        assert_eq!(prover.key().rawData, expected, "{wif}");
        assert_eq!(prover.key().service, psibase::VERIFY_K1);
        if v["network"] == "mainnet" {
            assert_eq!(prover.private_key().to_wif().as_deref(), Some(wif));
        }
    }
    for v in vectors["invalid"].as_array().unwrap() {
        let text = v["text"].as_str().unwrap();
        assert!(prover_from_key_option(text).is_err(), "{text:?}");
    }
}

/// The texts psinode prints for a `--key` it refuses
/// (`programs/psinode/main.cpp:304-345`)
#[test]
fn key_option_errors() {
    let e = |s: &str| prover_from_key_option(s).err().unwrap().to_string();
    assert_eq!(
        e("some-file.pem"),
        "Not implemented: Key must be a ClaimKey object or a secp256k1 private key in WIF"
    );
    assert_eq!(
        e(r#"{"service":"auth-sig","rawData":"00"}"#),
        "Not implemented: keys from service auth-sig"
    );
    // a K1 key under an R1 verifier
    let key = psinode_prover::PrivateKey::generate(psibase::KeyType::Secp256k1);
    let hex: String = key
        .to_sec1_der()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    assert_eq!(
        e(&format!(r#"{{"service":"verify-r1","rawData":"{hex}"}}"#)),
        "verify-r1 does not verify this kind of key"
    );
}
