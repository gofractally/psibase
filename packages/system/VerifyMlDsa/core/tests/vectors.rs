//! `verify_mldsa_core` against published vectors (tests/data/SOURCES.md)
//! and against signatures made here with keys from fixed seeds.

use ml_dsa::{ExpandedSigningKey, MlDsa44, MlDsa65, MlDsa87, MlDsaParams};
use serde_json::Value;
use verify_mldsa_core::{verify, verify_message, Error, SPKI_44, SPKI_65};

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

/// NIST's signature verification cases for the two parameter sets. The
/// "pure" groups are this scheme: each case is accepted or refused as the
/// file says. The "preHash" groups are HashML-DSA, signatures over a
/// declared hash of the message: every one is refused here, also those the
/// file calls valid for that scheme.
#[test]
fn nist_acvp_sigver() {
    let root = json("acvp_ml_dsa_sigver_fips204.json");
    let (mut accepted, mut refused, mut prehash) = (0, 0, 0);
    for group in root["testGroups"].as_array().unwrap() {
        let prefix = match group["parameterSet"].as_str().unwrap() {
            "ML-DSA-44" => &SPKI_44,
            "ML-DSA-65" => &SPKI_65,
            other => panic!("{other}"),
        };
        assert_eq!(group["signatureInterface"], "external");
        let pure = match group["preHash"].as_str().unwrap() {
            "pure" => true,
            "preHash" => false,
            other => panic!("{other}"),
        };
        for test in group["tests"].as_array().unwrap() {
            let name = format!("tgId {} tcId {}", group["tgId"], test["tcId"]);
            let field = |name: &str| hex(test[name].as_str().unwrap());
            let result = verify_message(
                &spki(prefix, &field("pk")),
                &field("context"),
                &field("message"),
                &field("signature"),
            );
            if !pure {
                assert_eq!(result, Err(Error::InvalidSignature), "{name}");
                prehash += 1;
            } else if test["testPassed"].as_bool().unwrap() {
                assert_eq!(result, Ok(()), "{name}: {}", test["reason"]);
                accepted += 1;
            } else {
                assert_eq!(
                    result,
                    Err(Error::InvalidSignature),
                    "{name}: {}",
                    test["reason"]
                );
                refused += 1;
            }
        }
    }
    assert_eq!((accepted, refused, prehash), (6, 24, 30));
}

/// Every case of a Wycheproof file: (accepted, refused)
fn wycheproof(file: &str, prefix: &[u8; 22], key_size: usize) -> (usize, usize) {
    let root = json(file);
    let (mut accepted, mut refused) = (0, 0);
    for group in root["testGroups"].as_array().unwrap() {
        let key = hex(group["publicKey"].as_str().unwrap());
        // The file's own DER of a key is the claim, byte for byte (the file
        // has it for keys of a wrong length too, which are no claim).
        let der = hex(group["publicKeyDer"].as_str().unwrap());
        if key.len() == key_size {
            assert_eq!(der, spki(prefix, &key));
        }
        for test in group["tests"].as_array().unwrap() {
            let name = format!("{file} tcId {}", test["tcId"]);
            let context = hex(test["ctx"].as_str().unwrap_or(""));
            let message = hex(test["msg"].as_str().unwrap());
            let proof = hex(test["sig"].as_str().unwrap());
            let results = [
                verify_message(&der, &context, &message, &proof),
                verify_message(&spki(prefix, &key), &context, &message, &proof),
            ];
            match test["result"].as_str().unwrap() {
                "valid" => {
                    assert_eq!(results, [Ok(()), Ok(())], "{name}: {}", test["comment"]);
                    accepted += 1;
                }
                "invalid" => {
                    assert!(
                        results.iter().all(Result::is_err),
                        "{name}: {}",
                        test["comment"]
                    );
                    refused += 1;
                }
                // (neither file has an "acceptable" case; one that appears
                // has to be decided here)
                other => panic!("{name}: result {other}"),
            }
        }
    }
    assert_eq!(
        accepted + refused,
        root["numberOfTests"].as_u64().unwrap() as usize
    );
    (accepted, refused)
}

#[test]
fn wycheproof_ml_dsa_44() {
    assert_eq!(
        wycheproof("mldsa_44_verify_test.json", &SPKI_44, 1312),
        (77, 103)
    );
}

#[test]
fn wycheproof_ml_dsa_65() {
    assert_eq!(
        wycheproof("mldsa_65_verify_test.json", &SPKI_65, 1952),
        (79, 131)
    );
}

// ---------------------------------------------------------------------
// Signatures made here: a key from a fixed seed, over a 32-byte id.

const ID: [u8; 32] = [0x5a; 32];

/// The public key of the key made from `seed`, and its signature
/// (deterministic) over `message` with `context`
fn signed<P: MlDsaParams>(seed: u8, context: &[u8], message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let key = ExpandedSigningKey::<P>::from_seed(&[seed; 32].into());
    let signature = key.sign_deterministic(message, context).unwrap();
    (
        key.verifying_key().encode().to_vec(),
        signature.encode().to_vec(),
    )
}

/// (claim, proof) of each parameter set
fn both() -> [(Vec<u8>, Vec<u8>); 2] {
    let (key, proof) = signed::<MlDsa44>(7, b"", &ID);
    assert_eq!((key.len(), proof.len()), (1312, 2420));
    let first = (spki(&SPKI_44, &key), proof);
    let (key, proof) = signed::<MlDsa65>(7, b"", &ID);
    assert_eq!((key.len(), proof.len()), (1952, 3309));
    [first, (spki(&SPKI_65, &key), proof)]
}

#[test]
fn a_signature_over_the_id_and_single_bits_changed() {
    for (key, proof) in both() {
        assert_eq!(verify(&key, &ID, &proof), Ok(()));

        for bit in 0..256 {
            let mut id = ID;
            id[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(verify(&key, &id, &proof), Err(Error::InvalidSignature));
        }
        // Every bit of the first and the last bytes of the proof (the
        // commitment hash; the hints and their padding), and one bit of
        // every byte between
        let all = |at: usize| at < 64 || at + 128 >= proof.len();
        for bit in 0..proof.len() * 8 {
            if !all(bit / 8) && bit % 8 != (bit / 8) % 8 {
                continue;
            }
            let mut changed = proof.clone();
            changed[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(
                verify(&key, &ID, &changed),
                Err(Error::InvalidSignature),
                "bit {bit} of the proof"
            );
        }
        // Every bit of what precedes the key and of its seed, and one bit
        // of every byte after
        for bit in 0..key.len() * 8 {
            if bit / 8 >= 22 + 32 && bit % 8 != (bit / 8) % 8 {
                continue;
            }
            let mut changed = key.clone();
            changed[bit / 8] ^= 1 << (bit % 8);
            assert!(
                verify(&changed, &ID, &proof).is_err(),
                "bit {bit} of the key"
            );
        }
    }
}

#[test]
fn proofs_and_keys_of_every_wrong_length() {
    for (key, proof) in both() {
        for length in 0..proof.len() {
            assert_eq!(
                verify(&key, &ID, &proof[..length]),
                Err(Error::InvalidSignature)
            );
        }
        for extra in [1, 2, 889, 10000] {
            let mut long = proof.clone();
            long.resize(proof.len() + extra, 0);
            assert_eq!(verify(&key, &ID, &long), Err(Error::InvalidSignature));
        }
        for length in 0..key.len() {
            assert_eq!(
                verify(&key[..length], &ID, &proof),
                Err(Error::UnsupportedKey)
            );
        }
        for extra in [1, 2, 640, 10000] {
            let mut long = key.clone();
            long.resize(key.len() + extra, 0);
            assert_eq!(verify(&long, &ID, &proof), Err(Error::UnsupportedKey));
        }
        // The key alone, without the SubjectPublicKeyInfo around it
        assert_eq!(verify(&key[22..], &ID, &proof), Err(Error::UnsupportedKey));
    }
}

/// The key says the parameter set: a signature of the other set is not its
/// signature, a key under the other set's identifier is no key, and
/// ML-DSA-87 is not accepted at all.
#[test]
fn the_parameter_sets_are_not_mixed() {
    let [(key_44, proof_44), (key_65, proof_65)] = both();
    assert_eq!(
        verify(&key_44, &ID, &proof_65),
        Err(Error::InvalidSignature)
    );
    assert_eq!(
        verify(&key_65, &ID, &proof_44),
        Err(Error::InvalidSignature)
    );
    assert_eq!(
        verify(&spki(&SPKI_65, &key_44[22..]), &ID, &proof_44),
        Err(Error::UnsupportedKey)
    );
    assert_eq!(
        verify(&spki(&SPKI_44, &key_65[22..]), &ID, &proof_65),
        Err(Error::UnsupportedKey)
    );
    // The identifier alone changed, lengths as they were
    let mut other = key_44.clone();
    other[16] = 0x12;
    assert_eq!(verify(&other, &ID, &proof_44), Err(Error::UnsupportedKey));

    let (key, proof) = signed::<MlDsa87>(7, b"", &ID);
    assert_eq!((key.len(), proof.len()), (2592, 4627));
    // SubjectPublicKeyInfo { id-ml-dsa-87 }, 2592 bytes
    let mut key_87 = vec![
        0x30, 0x82, 0x0a, 0x32, 0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04,
        0x03, 0x13, 0x03, 0x82, 0x0a, 0x21, 0x00,
    ];
    key_87.extend_from_slice(&key);
    assert_eq!(verify(&key_87, &ID, &proof), Err(Error::UnsupportedKey));
}

/// The id is the whole message and the context is empty.
#[test]
fn another_key_another_message_another_context() {
    for (key, proof) in both() {
        let refused = Err(Error::InvalidSignature);
        let (prefix, other, with_context, longer) = if key.len() == 22 + 1312 {
            (
                &SPKI_44,
                signed::<MlDsa44>(8, b"", &ID),
                signed::<MlDsa44>(7, b"x", &ID).1,
                signed::<MlDsa44>(7, b"", &[0x5a; 33]).1,
            )
        } else {
            (
                &SPKI_65,
                signed::<MlDsa65>(8, b"", &ID),
                signed::<MlDsa65>(7, b"x", &ID).1,
                signed::<MlDsa65>(7, b"", &[0x5a; 33]).1,
            )
        };
        let other_key = spki(prefix, &other.0);
        assert_eq!(verify(&other_key, &ID, &other.1), Ok(()));
        assert_eq!(verify(&other_key, &ID, &proof), refused);
        assert_eq!(verify(&key, &ID, &other.1), refused);

        assert_eq!(verify(&key, &ID, &with_context), refused);
        assert_eq!(verify_message(&key, b"x", &ID, &with_context), Ok(()));
        assert_eq!(verify_message(&key, b"x", &ID, &proof), refused);
        assert_eq!(verify(&key, &ID, &longer), refused);
        assert_eq!(verify_message(&key, b"", &[0x5a; 33], &longer), Ok(()));
        // A context longer than the scheme has is refused, not a panic
        assert_eq!(verify_message(&key, &[0; 256], &ID, &proof), refused);
    }
}
