//! Writes and checks `doc/consensus/vectors/bls.json`: keys, messages,
//! signatures and what the `verify-bls` service must answer for each
//! (gofractally/psibase#2399). The C++ test of the service
//! (`packages/system/VerifyBls/test`) runs every case against the service's
//! wasm; this test is the Rust reader, on the Rust interface of blst.
//!
//! Everything in the file is made here from fixed values. The test fails
//! when the file is not what that gives, and when a case's `valid` is not
//! what the Rust verifier answers. Run it with `PSIBASE_WRITE_BLS_VECTORS=1`
//! to rewrite the file.
#![allow(non_snake_case)]

#[path = "../../psinode-net/tests/vectors/mod.rs"]
mod vectors;

use psibase::sha256;
use psinode_net::aggregate_commit_preimage;
use vectors::bls::*;
use vectors::{unhex, J};

struct Case {
    name: String,
    method: &'static str,
    hash: Option<[u8; 32]>,
    /// Of a proof of possession: the account it is presented for
    account: Option<&'static str>,
    keys: Vec<Vec<u8>>,
    proof: Vec<u8>,
    valid: bool,
    why: &'static str,
}

fn decide(case: &Case) -> bool {
    match case.method {
        "verifySys" => {
            case.keys.len() == 1 && verify(&case.keys[0], &case.hash.unwrap(), &case.proof)
        }
        "verifyAgg" => verify_aggregate(&case.keys, &case.hash.unwrap(), &case.proof),
        "verifyPop" => {
            case.keys.len() == 1
                && verify_possession(account(case.account.unwrap()), &case.keys[0], &case.proof)
        }
        other => panic!("unknown method {}", other),
    }
}

fn account(name: &str) -> psibase::AccountNumber {
    name.parse().unwrap()
}

/// The accounts each test key has a proof of possession for in the file:
/// those of the tests that register keys (`Producers-test.cpp`, and the
/// runs on a node).
const ACCOUNTS: [&str; 6] = ["dana", "elena", "frank", "gary", "a", "bobfinal1"];

const NAMES: [&str; 5] = ["a", "b", "c", "d", "e"];

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let hash: [u8; 32] = sha256(b"psibase bls vector: a message").into();
    let other_hash: [u8; 32] = sha256(b"psibase bls vector: another message").into();
    let a = secret("a");
    let b = secret("b");
    let pk_a = public(&a);
    let pk_b = public(&b);
    let sig_a = sign(&a, &hash);

    let mut one = |name: &str, key: Vec<u8>, hash_: [u8; 32], proof: Vec<u8>, valid, why| {
        out.push(Case {
            name: name.to_string(),
            method: "verifySys",
            hash: Some(hash_),
            account: None,
            keys: vec![key],
            proof,
            valid,
            why,
        })
    };
    one("one key", pk_a.to_vec(), hash, sig_a.to_vec(), true, "");
    one(
        "one key, another message",
        pk_a.to_vec(),
        other_hash,
        sig_a.to_vec(),
        false,
        "the signature is of another message",
    );
    one(
        "one key, another key's signature",
        pk_a.to_vec(),
        hash,
        sign(&b, &hash).to_vec(),
        false,
        "the signature is another key's",
    );
    let mut flipped = sig_a;
    flipped[95] ^= 1;
    one(
        "one key, a bit of the signature changed",
        pk_a.to_vec(),
        hash,
        flipped.to_vec(),
        false,
        "not the signature, whether or not it is still a point",
    );
    one(
        "one key, the negated signature",
        pk_a.to_vec(),
        hash,
        negated(sig_a).to_vec(),
        false,
        "the other square root is the negated key's signature",
    );
    one(
        "one key, the negated key",
        negated(pk_a).to_vec(),
        hash,
        sig_a.to_vec(),
        false,
        "the other square root is another key",
    );
    let mut infinity_key = [0u8; KEY_SIZE];
    infinity_key[0] = 0xc0;
    let mut infinity_sig = [0u8; SIGNATURE_SIZE];
    infinity_sig[0] = 0xc0;
    one(
        "the key at infinity",
        infinity_key.to_vec(),
        hash,
        infinity_sig.to_vec(),
        false,
        "the point at infinity is not a key (its signature of anything is the point at infinity)",
    );
    one(
        "the signature at infinity",
        pk_a.to_vec(),
        hash,
        infinity_sig.to_vec(),
        false,
        "the point at infinity is not a signature",
    );
    one(
        "a key outside the subgroup",
        outside_g1().to_vec(),
        hash,
        sig_a.to_vec(),
        false,
        "on the curve, not of prime order",
    );
    one(
        "a signature outside the subgroup",
        pk_a.to_vec(),
        hash,
        outside_g2().to_vec(),
        false,
        "on the curve, not of prime order",
    );
    one(
        "a key of 47 bytes",
        pk_a[..47].to_vec(),
        hash,
        sig_a.to_vec(),
        false,
        "length",
    );
    let mut long_key = pk_a.to_vec();
    long_key.push(0);
    one(
        "a key of 49 bytes",
        long_key,
        hash,
        sig_a.to_vec(),
        false,
        "length",
    );
    one(
        "an uncompressed key",
        a.sk_to_pk().serialize().to_vec(),
        hash,
        sig_a.to_vec(),
        false,
        "96 bytes: only the compressed form is a key",
    );
    one(
        "a signature of 95 bytes",
        pk_a.to_vec(),
        hash,
        sig_a[..95].to_vec(),
        false,
        "length",
    );
    let mut unflagged = pk_a;
    unflagged[0] &= 0x7f;
    one(
        "a key without the compression flag",
        unflagged.to_vec(),
        hash,
        sig_a.to_vec(),
        false,
        "48 bytes that do not say they are compressed",
    );
    one("a key that is the field's prime", unhex("9a0111ea397fe69a4b1ba7b6434bacd764774b84f38512bf6730d2a0f6b0f6241eabfffeb153ffffb9feffffffffaaab"), hash, sig_a.to_vec(), false,
        "a coordinate not below the prime (the prime itself, with the flag)");

    // ---- One signature of several keys
    let secrets: Vec<_> = NAMES.iter().map(|n| secret(n)).collect();
    let keys: Vec<Vec<u8>> = secrets.iter().map(|s| public(s).to_vec()).collect();
    let sigs: Vec<[u8; SIGNATURE_SIZE]> = secrets.iter().map(|s| sign(s, &hash)).collect();
    let mut several =
        |name: &str, keys_: Vec<Vec<u8>>, hash_: [u8; 32], proof: Vec<u8>, valid, why| {
            out.push(Case {
                name: name.to_string(),
                method: "verifyAgg",
                hash: Some(hash_),
                account: None,
                keys: keys_,
                proof,
                valid,
                why,
            })
        };
    several(
        "several: one key",
        vec![keys[0].clone()],
        hash,
        sigs[0].to_vec(),
        true,
        "a sum of one",
    );
    several(
        "several: four of four",
        keys[..4].to_vec(),
        hash,
        aggregate(&sigs[..4]).to_vec(),
        true,
        "",
    );
    let three = [sigs[0], sigs[2], sigs[3]];
    let three_keys = vec![keys[0].clone(), keys[2].clone(), keys[3].clone()];
    several(
        "several: three of four",
        three_keys.clone(),
        hash,
        aggregate(&three).to_vec(),
        true,
        "",
    );
    several(
        "several: three of four, in another order",
        vec![keys[3].clone(), keys[0].clone(), keys[2].clone()],
        hash,
        aggregate(&three).to_vec(),
        true,
        "a sum has no order",
    );
    several(
        "several: three signed, four named",
        keys[..4].to_vec(),
        hash,
        aggregate(&three).to_vec(),
        false,
        "a key is named whose holder did not sign",
    );
    several(
        "several: four signed, three named",
        three_keys.clone(),
        hash,
        aggregate(&sigs[..4]).to_vec(),
        false,
        "a signature is in the sum whose key is not named",
    );
    several(
        "several: another message",
        three_keys.clone(),
        other_hash,
        aggregate(&three).to_vec(),
        false,
        "the signatures are of another message",
    );
    several(
        "several: a key named twice",
        vec![
            keys[0].clone(),
            keys[0].clone(),
            keys[2].clone(),
            keys[3].clone(),
        ],
        hash,
        aggregate(&three).to_vec(),
        false,
        "a key listed twice counts twice",
    );
    several(
        "several: no keys",
        Vec::new(),
        hash,
        sigs[0].to_vec(),
        false,
        "nothing to verify against",
    );
    several(
        "several: keys that add up to nothing",
        vec![keys[0].clone(), negated(pk_a).to_vec()],
        hash,
        infinity_sig.to_vec(),
        false,
        "the sum of the keys is the point at infinity",
    );
    several(
        "several: one key outside the subgroup",
        vec![keys[0].clone(), outside_g1().to_vec()],
        hash,
        sigs[0].to_vec(),
        false,
        "every key is checked",
    );
    several(
        "several: one key of 47 bytes",
        vec![keys[0].clone(), keys[1][..47].to_vec()],
        hash,
        aggregate(&sigs[..2]).to_vec(),
        false,
        "length",
    );
    // What a proof of possession is for. The second key is e - a: nobody
    // holds its secret, and the "sum" of a and it is e, so the holder of e
    // alone signs for both. verifyAgg accepts it: it must only be given keys
    // whose possession was proved.
    let e = secret("e");
    let rogue = key_difference(&public(&e), &pk_a);
    several("several: a key made from another's (no secret behind it)", vec![pk_a.to_vec(), rogue.to_vec()],
        hash, sign(&e, &hash).to_vec(), true,
        "valid as a sum: the second key is e - a, and e signed alone. Such a key has no proof of possession; whoever admits keys to a set checks the proof first");
    for n in [21usize, 100] {
        let secrets: Vec<_> = (0..n)
            .map(|i| secret(&format!("of {} #{}", n, i)))
            .collect();
        let keys: Vec<Vec<u8>> = secrets.iter().map(|s| public(s).to_vec()).collect();
        let sigs: Vec<[u8; SIGNATURE_SIZE]> = secrets.iter().map(|s| sign(s, &hash)).collect();
        out.push(Case {
            name: format!("several: {} of {}", n, n),
            method: "verifyAgg",
            hash: Some(hash),
            account: None,
            keys,
            proof: aggregate(&sigs).to_vec(),
            valid: true,
            why: "",
        });
    }

    // ---- Proofs of possession, each made for one account
    let mut pop = |name: &str, who: &'static str, key: Vec<u8>, proof: Vec<u8>, valid, why| {
        out.push(Case {
            name: name.to_string(),
            method: "verifyPop",
            hash: None,
            account: Some(who),
            keys: vec![key],
            proof,
            valid,
            why,
        })
    };
    pop(
        "possession",
        "dana",
        pk_a.to_vec(),
        possession(&a, account("dana")).to_vec(),
        true,
        "",
    );
    pop("possession: the same proof for another account", "elena", pk_a.to_vec(),
        possession(&a, account("dana")).to_vec(), false,
        "the proof was made for dana: the account is part of what is signed, so a proof that was used cannot be used by another");
    pop(
        "possession: the same key, its holder's proof for the other account",
        "elena",
        pk_a.to_vec(),
        possession(&a, account("elena")).to_vec(),
        true,
        "the holder of a key can make a proof for any account",
    );
    pop(
        "possession: another key's proof",
        "dana",
        pk_a.to_vec(),
        possession(&b, account("dana")).to_vec(),
        false,
        "the proof is another key's",
    );
    pop(
        "possession: a proof over the key alone",
        "dana",
        pk_a.to_vec(),
        possession_of_no_account(&a).to_vec(),
        false,
        "the scheme's own proof, which names no account, is not taken",
    );
    pop("possession: a signature of the same bytes, not a proof", "dana", pk_a.to_vec(),
        a.sign(&possession_message(account("dana"), &pk_a), SIGNATURE_TAG, &[]).compress().to_vec(), false,
        "signed under the tag of signatures: a signature of some message can never be taken for a proof");
    pop(
        "possession: the key made from another's",
        "dana",
        rogue.to_vec(),
        possession(&e, account("dana")).to_vec(),
        false,
        "nobody can make this key's proof",
    );
    pop(
        "possession: the key at infinity",
        "dana",
        infinity_key.to_vec(),
        infinity_sig.to_vec(),
        false,
        "the point at infinity is not a key",
    );
    pop(
        "possession: a key outside the subgroup",
        "dana",
        outside_g1().to_vec(),
        possession(&a, account("dana")).to_vec(),
        false,
        "on the curve, not of prime order",
    );
    let _ = pk_b;
    out
}

fn document() -> J {
    let cases = cases();
    for case in &cases {
        assert_eq!(decide(case), case.valid, "{}", case.name);
    }
    // What the producers of a block sign for its finality, and the proof.
    let block_id = sha256(b"psibase bls vector: a block");
    let preimage = aggregate_commit_preimage(&block_id);
    let commit_hash: [u8; 32] = sha256(&preimage).into();
    let producers = ["a", "b", "c", "d"];
    let signed = [true, false, true, true];
    let mut sum = Vec::new();
    let mut keys = Vec::new();
    let mut list = Vec::new();
    for (name, signed) in producers.iter().zip(signed) {
        let sk = secret(name);
        let sig = sign(&sk, &commit_hash);
        if signed {
            sum.push(sig);
            keys.push(public(&sk).to_vec());
        }
        list.push(J::Obj(vec![
            ("producer", J::str(*name)),
            ("key", J::hex(&public(&sk))),
            ("signed", J::Bool(signed)),
            ("signature", J::hex(&sig)),
        ]));
    }
    let proof = aggregate(&sum);
    assert!(verify_aggregate(&keys, &commit_hash, &proof));
    assert_eq!(signers(&bitmap(&signed), 4).unwrap(), signed);

    J::Obj(vec![
        (
            "scheme",
            J::str("BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_"),
        ),
        (
            "signatureTag",
            J::str(String::from_utf8(SIGNATURE_TAG.to_vec()).unwrap()),
        ),
        (
            "possessionTag",
            J::str(String::from_utf8(POSSESSION_TAG.to_vec()).unwrap()),
        ),
        (
            "keys",
            J::Arr(
                NAMES
                    .iter()
                    .map(|name| {
                        let sk = secret(name);
                        J::Obj(vec![
                            ("name", J::str(*name)),
                            ("secret", J::hex(&sk.to_bytes())),
                            ("public", J::hex(&public(&sk))),
                            (
                                "possessions",
                                J::Arr(
                                    ACCOUNTS
                                        .iter()
                                        .map(|who| {
                                            J::Obj(vec![
                                                ("account", J::str(*who)),
                                                ("proof", J::hex(&possession(&sk, account(who)))),
                                            ])
                                        })
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "commit",
            J::Obj(vec![
                ("blockId", J::hex(&block_id[..])),
                ("preimage", J::hex(&preimage)),
                ("sha256", J::hex(&commit_hash)),
                ("producers", J::Arr(list)),
                ("signers", J::hex(&bitmap(&signed))),
                ("signature", J::hex(&proof)),
            ]),
        ),
        (
            "cases",
            J::Arr(
                cases
                    .iter()
                    .map(|c| {
                        J::Obj(vec![
                            ("name", J::str(c.name.clone())),
                            ("method", J::str(c.method)),
                            ("hash", c.hash.map_or(J::Null, |h| J::hex(&h))),
                            ("account", c.account.map_or(J::Null, J::str)),
                            ("keys", J::Arr(c.keys.iter().map(|k| J::hex(k)).collect())),
                            ("proof", J::hex(&c.proof)),
                            ("valid", J::Bool(c.valid)),
                            ("why", J::str(c.why)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

#[test]
fn bls_vectors_are_current() {
    let path = vectors::bls_path();
    let mut expected = String::new();
    document().write(0, &mut expected);
    expected.push('\n');
    if std::env::var_os("PSIBASE_WRITE_BLS_VECTORS").is_some() {
        std::fs::write(&path, &expected).unwrap();
        println!("wrote {}", path.display());
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text == expected,
        "{} is not what tests/bls_vectors.rs gives; see doc/consensus/vectors/README.md",
        path.display()
    );
}

/// The file as a reader sees it: every case, by what is in the file alone.
#[test]
fn bls_vectors_verify() {
    let text = std::fs::read_to_string(vectors::bls_path()).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let bytes = |v: &serde_json::Value| unhex(v.as_str().unwrap());
    let mut count = 0;
    for case in doc["cases"].as_array().unwrap() {
        let keys: Vec<Vec<u8>> = case["keys"].as_array().unwrap().iter().map(bytes).collect();
        let proof = bytes(&case["proof"]);
        let hash = (!case["hash"].is_null()).then(|| bytes(&case["hash"]));
        let got = match case["method"].as_str().unwrap() {
            "verifySys" => keys.len() == 1 && verify(&keys[0], hash.as_ref().unwrap(), &proof),
            "verifyAgg" => verify_aggregate(&keys, hash.as_ref().unwrap(), &proof),
            "verifyPop" => {
                keys.len() == 1
                    && verify_possession(
                        account(case["account"].as_str().unwrap()),
                        &keys[0],
                        &proof,
                    )
            }
            other => panic!("unknown method {}", other),
        };
        assert_eq!(got, case["valid"].as_bool().unwrap(), "{}", case["name"]);
        count += 1;
    }
    assert!(count >= 30);
    for key in doc["keys"].as_array().unwrap() {
        let possessions = key["possessions"].as_array().unwrap();
        assert_eq!(possessions.len(), ACCOUNTS.len());
        for (i, p) in possessions.iter().enumerate() {
            let who = account(p["account"].as_str().unwrap());
            assert!(verify_possession(
                who,
                &bytes(&key["public"]),
                &bytes(&p["proof"])
            ));
            // and for no other account
            let other = account(ACCOUNTS[(i + 1) % ACCOUNTS.len()]);
            assert!(!verify_possession(
                other,
                &bytes(&key["public"]),
                &bytes(&p["proof"])
            ));
        }
    }
    let commit = &doc["commit"];
    let block_id: psibase::Checksum256 = bytes(&commit["blockId"]).try_into().unwrap();
    assert_eq!(
        aggregate_commit_preimage(&block_id).to_vec(),
        bytes(&commit["preimage"])
    );
    assert_eq!(
        sha256(&bytes(&commit["preimage"])).to_vec(),
        bytes(&commit["sha256"])
    );
    let producers = commit["producers"].as_array().unwrap();
    let named = signers(&bytes(&commit["signers"]), producers.len()).unwrap();
    let mut keys = Vec::new();
    for (producer, named) in producers.iter().zip(&named) {
        assert_eq!(producer["signed"].as_bool().unwrap(), *named);
        assert!(verify(
            &bytes(&producer["key"]),
            &bytes(&commit["sha256"]),
            &bytes(&producer["signature"])
        ));
        if *named {
            keys.push(bytes(&producer["key"]));
        }
    }
    assert!(verify_aggregate(
        &keys,
        &bytes(&commit["sha256"]),
        &bytes(&commit["signature"])
    ));
}

/// Vectors this project did not make: the published BLS test vectors of the
/// Ethereum consensus specifications, which use this ciphersuite with
/// 32-byte messages (`doc/consensus/vectors/bls-published.json`; its
/// `source` and `licence` members say where it is from). `bls.json` is blst
/// checked against blst; these are another implementer's answers.
#[test]
fn published_vectors_verify() {
    let path = vectors::bls_path().with_file_name("bls-published.json");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(doc["scheme"].as_str().unwrap().as_bytes(), SIGNATURE_TAG);
    let bytes = |v: &serde_json::Value| unhex(v.as_str().unwrap());
    let (mut valid, mut invalid) = (0, 0);
    for case in doc["verify"].as_array().unwrap() {
        let got = verify(
            &bytes(&case["pubkey"]),
            &bytes(&case["message"]),
            &bytes(&case["signature"]),
        );
        assert_eq!(got, case["output"].as_bool().unwrap(), "{}", case["name"]);
        if got {
            valid += 1
        } else {
            invalid += 1
        }
    }
    for case in doc["fast_aggregate_verify"].as_array().unwrap() {
        let keys: Vec<Vec<u8>> = case["pubkeys"]
            .as_array()
            .unwrap()
            .iter()
            .map(bytes)
            .collect();
        let got = verify_aggregate(&keys, &bytes(&case["message"]), &bytes(&case["signature"]));
        assert_eq!(got, case["output"].as_bool().unwrap(), "{}", case["name"]);
        if got {
            valid += 1
        } else {
            invalid += 1
        }
    }
    assert_eq!((valid, invalid), (13, 28));
}
