//! THE CASES THE NODE'S MEASUREMENTS GIVE THE BUILT SERVICE: what the
//! `verify-mld` service is asked in a claim's run (the 32 bytes that were
//! signed, the key, the proof) and what it must answer, written as a file
//! for the node's own tests, which run the built module as the node runs a
//! claim's code and have no signer for this scheme.
//!
//! What a case must answer is what `verify_mldsa_core::verify` answers
//! here, natively: the node's test holds the built module to the same.
//!
//! The published vectors (tests/data/SOURCES.md) sign messages of any
//! length, most with a context: the service is asked about 32 bytes with
//! the empty context. A vector whose message is 32 bytes and whose context
//! is empty is a case as it is; of every other, its key and its signature
//! are given with 32 other bytes, which the service refuses after the whole
//! of its work or, where the vector's own fault is found first, before it.
//!
//! Not in the set (ignored): it writes the file the environment names and
//! holds no rule.
//! `CLAIM_CASES_OUT=<file> cargo test --target <host> -p verify-mldsa-core --test claim_cases -- --ignored`

use ml_dsa::{ExpandedSigningKey, MlDsa44, MlDsa65, MlDsa87, MlDsaParams};
use serde_json::Value;
use std::fmt::Write;
use verify_mldsa_core::{verify, SPKI_44, SPKI_65};

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A vector file, which is stored compressed (`<file>.gz`)
fn json(file: &str) -> Value {
    use std::io::Read;
    let path = format!("{}/tests/data/{file}.gz", env!("CARGO_MANIFEST_DIR"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn spki(prefix: &[u8; 22], key: &[u8]) -> Vec<u8> {
    [&prefix[..], key].concat()
}

/// The public key of the key made from `seed`, and its signature
/// (deterministic) over `message` with `context`
fn signed<P: MlDsaParams>(seed: u8, context: &[u8], message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let key = Box::new(ExpandedSigningKey::<P>::from_seed(&[seed; 32].into()));
    let signature = key.sign_deterministic(message, context).unwrap();
    (
        key.verifying_key().encode().to_vec(),
        signature.encode().to_vec(),
    )
}

/// What a vector's key and signature are asked about where its own message
/// is not 32 bytes with the empty context
const ID: [u8; 32] = [0x5a; 32];

/// The cases, as the lines of a JSON array
struct Cases(Vec<String>);

impl Cases {
    /// One case; `accepted`: what it must answer, where the case says
    fn add(&mut self, kind: &str, id: &[u8; 32], key: &[u8], proof: &[u8], accepted: Option<bool>) {
        let answer = verify(key, id, proof);
        if let Some(accepted) = accepted {
            assert_eq!(answer.is_ok(), accepted, "{kind}");
        }
        let of = |bytes: &[u8]| {
            bytes.iter().fold(String::new(), |mut text, byte| {
                write!(text, "{byte:02x}").unwrap();
                text
            })
        };
        let refused = match answer {
            Ok(()) => "null".to_string(),
            Err(why) => format!("\"{}\"", why.text()),
        };
        assert!(!kind.contains(['"', '\\']));
        self.0.push(format!(
            "{{\"kind\":\"{kind}\",\"hash\":\"{}\",\"key\":\"{}\",\"proof\":\"{}\",\"refused\":{refused}}}",
            of(id),
            of(key),
            of(proof)
        ));
    }

    /// What the service's own test asks of one parameter set
    /// (../../service/src/tests.rs), with eight keys
    fn made<P: MlDsaParams>(&mut self, set: &str, prefix: &[u8; 22]) -> (Vec<u8>, Vec<u8>) {
        let id = |seed: u8| -> [u8; 32] {
            std::array::from_fn(|i| {
                seed.wrapping_mul(31)
                    .wrapping_add((i as u8).wrapping_mul(7))
            })
        };
        let made: Vec<([u8; 32], Vec<u8>, Vec<u8>)> = (1..=8u8)
            .map(|seed| {
                let id = id(seed);
                let (key, proof) = signed::<P>(seed, b"", &id);
                (id, spki(prefix, &key), proof)
            })
            .collect();
        let kind = |what: &str| format!("{set}, {what}");
        for (i, (id, key, proof)) in made.iter().enumerate() {
            let other = &made[(i + 1) % made.len()];
            self.add(&kind("accepted"), id, key, proof, Some(true));
            let no = Some(false);
            self.add(&kind("refused: another hash"), &other.0, key, proof, no);
            self.add(&kind("refused: another key"), id, &other.1, proof, no);
        }
        let (id, key, proof) = &made[0];
        let no = Some(false);
        for (what, at) in [
            ("refused: one bit of the proof's first byte", 0),
            ("refused: one bit of the response", 1000),
            ("refused: one bit of the proof's last byte", proof.len() - 1),
        ] {
            let mut changed = proof.clone();
            changed[at] ^= 1;
            self.add(&kind(what), id, key, &changed, no);
        }
        let short = &proof[..proof.len() - 1];
        self.add(&kind("refused: a proof one byte short"), id, key, short, no);
        let mut long = proof.clone();
        long.push(0);
        self.add(&kind("refused: a proof one byte long"), id, key, &long, no);
        self.add(&kind("refused: no proof"), id, key, &[], no);
        let short = &key[..key.len() - 1];
        self.add(&kind("refused: a key one byte short"), id, short, proof, no);
        let mut trailing = key.clone();
        trailing.push(0);
        self.add(
            &kind("refused: a key one byte long"),
            id,
            &trailing,
            proof,
            no,
        );
        self.add(
            &kind("refused: the key without what precedes it"),
            id,
            &key[22..],
            proof,
            no,
        );
        self.add(&kind("refused: no key"), id, &[], proof, no);
        // Signatures with a context, and over a longer message that begins
        // with these 32 bytes
        let (_, with_context) = signed::<P>(1, b"x", id);
        self.add(
            &kind("refused: a signature with a context"),
            id,
            key,
            &with_context,
            no,
        );
        let mut longer = id.to_vec();
        longer.push(id[0]);
        let (_, proof_of_longer) = signed::<P>(1, b"", &longer);
        self.add(
            &kind("refused: a signature over a longer message"),
            id,
            key,
            &proof_of_longer,
            no,
        );
        (key.clone(), proof.clone())
    }

    /// Every case of a Wycheproof file
    fn wycheproof(&mut self, set: &str, file: &str) {
        let root = json(file);
        for group in root["testGroups"].as_array().unwrap() {
            // The file's own DER of a key is the claim, byte for byte (the
            // file has it for keys of a wrong length too, which are no
            // claim).
            let der = hex(group["publicKeyDer"].as_str().unwrap());
            for test in group["tests"].as_array().unwrap() {
                let context = hex(test["ctx"].as_str().unwrap_or(""));
                let message = hex(test["msg"].as_str().unwrap());
                let proof = hex(test["sig"].as_str().unwrap());
                let valid = test["result"].as_str().unwrap() == "valid";
                self.vector(
                    &format!("{set}, Wycheproof"),
                    &der,
                    &context,
                    &message,
                    &proof,
                    valid,
                );
            }
        }
    }

    /// One published vector, as the service is asked about it
    fn vector(
        &mut self,
        kind: &str,
        key: &[u8],
        context: &[u8],
        message: &[u8],
        proof: &[u8],
        valid: bool,
    ) {
        match <[u8; 32]>::try_from(message) {
            Ok(id) if context.is_empty() => self.add(
                &format!(
                    "{kind}: a vector over 32 bytes, {}",
                    if valid { "accepted" } else { "refused" }
                ),
                &id,
                key,
                proof,
                Some(valid),
            ),
            _ => self.add(
                &format!(
                    "{kind}: the key and signature of a vector that is {} for its own message, refused",
                    if valid { "valid" } else { "invalid" }
                ),
                &ID,
                key,
                proof,
                Some(false),
            ),
        }
    }
}

#[test]
#[ignore]
fn write_the_cases_of_a_claims_run() {
    let out = std::env::var_os("CLAIM_CASES_OUT").expect("CLAIM_CASES_OUT names the file");
    let mut cases = Cases(Vec::new());
    let (key_44, proof_44) = cases.made::<MlDsa44>("ML-DSA-44", &SPKI_44);
    let (key_65, proof_65) = cases.made::<MlDsa65>("ML-DSA-65", &SPKI_65);
    assert_eq!((key_44.len(), proof_44.len()), (22 + 1312, 2420));
    assert_eq!((key_65.len(), proof_65.len()), (22 + 1952, 3309));

    // The parameter sets are not mixed, and ML-DSA-87 is not accepted
    let no = Some(false);
    cases.add(
        "refused: a key of ML-DSA-44 with a signature of ML-DSA-65",
        &ID,
        &key_44,
        &proof_65,
        no,
    );
    cases.add(
        "refused: a key of ML-DSA-65 with a signature of ML-DSA-44",
        &ID,
        &key_65,
        &proof_44,
        no,
    );
    cases.add(
        "refused: a key of ML-DSA-44 under the other set's identifier",
        &ID,
        &spki(&SPKI_65, &key_44[22..]),
        &proof_44,
        no,
    );
    let (key, proof) = signed::<MlDsa87>(7, b"", &ID);
    // SubjectPublicKeyInfo { id-ml-dsa-87 }, 2592 bytes
    let mut key_87 = vec![
        0x30, 0x82, 0x0a, 0x32, 0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04,
        0x03, 0x13, 0x03, 0x82, 0x0a, 0x21, 0x00,
    ];
    key_87.extend_from_slice(&key);
    cases.add(
        "refused: a key and a signature of ML-DSA-87",
        &ID,
        &key_87,
        &proof,
        no,
    );

    // NIST's signature verification cases, the "pure" groups (the others
    // are another scheme's)
    let root = json("acvp_ml_dsa_sigver_fips204.json");
    for group in root["testGroups"].as_array().unwrap() {
        let (set, prefix) = match group["parameterSet"].as_str().unwrap() {
            "ML-DSA-44" => ("ML-DSA-44", &SPKI_44),
            "ML-DSA-65" => ("ML-DSA-65", &SPKI_65),
            other => panic!("{other}"),
        };
        let scheme = match group["preHash"].as_str().unwrap() {
            "pure" => "NIST",
            "preHash" => "NIST, HashML-DSA",
            other => panic!("{other}"),
        };
        for test in group["tests"].as_array().unwrap() {
            let field = |name: &str| hex(test[name].as_str().unwrap());
            cases.vector(
                &format!("{set}, {scheme}"),
                &spki(prefix, &field("pk")),
                &field("context"),
                &field("message"),
                &field("signature"),
                scheme == "NIST" && test["testPassed"].as_bool().unwrap(),
            );
        }
    }
    cases.wycheproof("ML-DSA-44", "mldsa_44_verify_test.json");
    cases.wycheproof("ML-DSA-65", "mldsa_65_verify_test.json");

    std::fs::write(&out, format!("[\n{}\n]\n", cases.0.join(",\n"))).unwrap();
    println!("{} cases written", cases.0.len());
}
