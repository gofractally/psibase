//! The provers that hold no key, and how a key answers for claims
//! (`Prover.cpp`, `OpenSSLProver.cpp`, `VerifyProver.cpp`).

use psibase::{AccountNumber, Checksum256, Claim, KeyType};
use psinode_prover::*;
use std::sync::Arc;

fn software(service: AccountNumber, key_type: KeyType) -> Arc<SoftwareProver> {
    Arc::new(SoftwareProver::with_key(service, PrivateKey::generate(key_type)).unwrap())
}

/// A claim for this key as a chain has it: under the code whose stored
/// bytes are `code`. A prover has no chain, so the tests make one up.
fn claim_under(code: &[u8], key: &HeldKey) -> Claim {
    Claim {
        verifier: psibase::sha256(code),
        rawData: key.rawData.clone(),
    }
}

/// A claim for this prover's key, under some code
fn claim_of(prover: &SoftwareProver) -> Claim {
    claim_under(b"a checker's code", &prover.key())
}

fn upper_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Test 19 of doc/consensus/claims-build.md, 5.10: a prover names its key
/// and no code. It answers for a claim with its key and any hash; not for
/// another key; and what it lists is keys.
#[test]
fn a_prover_answers_for_its_key_under_any_code() {
    let prover = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    // What it lists is its key: the type by its name, and the public half.
    // These are the bytes the node's call for its keys answers.
    let key = prover.key();
    assert_eq!(key.service, psibase::VERIFY_R1);
    assert_eq!(key.rawData, prover.private_key().public_key_der());
    let mut listed = Vec::new();
    prover.get_keys(&mut listed);
    assert_eq!(listed, [key.clone()]);
    assert_eq!(
        psio::json::encode::<psio::json::IJson, _>(&key),
        format!(
            r#"{{"service":"verify-r1","rawData":"{}"}}"#,
            upper_hex(&key.rawData)
        )
    );
    // For a claim with its key, whatever code the claim names: the code a
    // chain has for the key's type today, the code it has tomorrow, and
    // code that checks another type of key.
    for code in [&b"one checker"[..], b"the checker made again", b""] {
        let claim = claim_under(code, &key);
        let signature = prover.prove(b"x", &claim).unwrap();
        assert_eq!(verify(&key.rawData, b"x", &signature), Ok(()), "{code:?}");
        assert!(prover.remove(&claim), "{code:?}");
    }
    // Not for another key, under the same code
    let stranger = claim_under(
        b"one checker",
        &software(psibase::VERIFY_R1, KeyType::Secp256r1).key(),
    );
    assert!(prover.prove(b"x", &stranger).unwrap().is_empty());
    assert!(!prover.remove(&stranger));
    // Not for a claim that names no code, though it holds the key: such a
    // claim has the empty proof and no other.
    let none = Claim {
        verifier: Checksum256::default(),
        rawData: key.rawData.clone(),
    };
    assert!(prover.prove(b"x", &none).unwrap().is_empty());
    assert!(!prover.remove(&none));
}

#[test]
fn the_service_must_verify_the_key() {
    let k1 = || PrivateKey::generate(KeyType::Secp256k1);
    assert_eq!(
        SoftwareProver::with_key(psibase::VERIFY_R1, k1())
            .err()
            .unwrap()
            .to_string(),
        "verify-r1 does not verify this kind of key"
    );
    assert_eq!(
        SoftwareProver::generate(AccountNumber::from_exact("auth-sig").unwrap())
            .err()
            .unwrap()
            .to_string(),
        "Unsupported verify service: auth-sig"
    );
    for service in [psibase::VERIFY_K1, psibase::VERIFY_R1, psibase::VERIFY_BR1] {
        let prover = SoftwareProver::generate(service).unwrap();
        assert_eq!(prover.key().service, service);
        // a generated key is compressed
        assert!(prover.private_key().compressed());
    }
}

#[test]
fn compound_prover() {
    let a = software(psibase::VERIFY_K1, KeyType::Secp256k1);
    let b = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    let compound = CompoundProver::new();
    assert!(compound.prove(b"x", &claim_of(&a)).unwrap().is_empty());
    compound.add(a.clone());
    compound.add(b.clone());
    let mut keys = Vec::new();
    compound.get_keys(&mut keys);
    assert_eq!(keys, [a.key(), b.key()]);
    let mut at_rest = Vec::new();
    compound.get_claim_keys(&mut at_rest);
    assert_eq!(at_rest, [a.claim_key(), b.claim_key()]);
    for prover in [&a, &b] {
        let signature = compound.prove(b"x", &claim_of(prover)).unwrap();
        assert_eq!(verify(&prover.key().rawData, b"x", &signature), Ok(()));
    }

    // nested, as the node nests the keys of a PKCS #11 session
    let outer = CompoundProver::new();
    let inner: Arc<dyn Prover> = Arc::new(compound);
    outer.add(inner.clone());
    assert_eq!(outer.prove(b"x", &claim_of(&b)).unwrap().len(), 64);

    // remove by claim never removes the compound itself, only the member
    assert!(!outer.remove(&claim_of(&a)));
    assert!(outer.prove(b"x", &claim_of(&a)).unwrap().is_empty());
    assert_eq!(outer.prove(b"x", &claim_of(&b)).unwrap().len(), 64);
    // remove by identity
    outer.remove_prover(&inner);
    assert!(outer.is_empty());
    assert!(outer.prove(b"x", &claim_of(&b)).unwrap().is_empty());
}

#[test]
fn checked_and_fixed_provers() {
    let a = software(psibase::VERIFY_K1, KeyType::Secp256k1);
    let compound = Arc::new(CompoundProver::new());
    compound.add(a.clone());
    let checked = CheckedProver::new(compound.clone());
    assert_eq!(checked.prove(b"x", &claim_of(&a)).unwrap().len(), 64);
    // A claim that names no code needs no proof.
    let none = Claim {
        verifier: Checksum256::default(),
        rawData: vec![],
    };
    assert!(checked.prove(b"x", &none).unwrap().is_empty());
    // No key: the text of the C++ exception, with the claim as JSON
    let stranger = claim_of(&software(psibase::VERIFY_K1, KeyType::Secp256k1));
    let error = checked.prove(b"x", &stranger).err().unwrap().to_string();
    assert_eq!(
        error,
        format!(
            r#"No key found for {{"verifier":"{}","rawData":"{}"}}"#,
            upper_hex(&stranger.verifier[..]),
            upper_hex(&stranger.rawData)
        )
    );
    let mut keys = Vec::new();
    checked.get_keys(&mut keys);
    assert_eq!(keys, [a.key()]);

    let fixed = FixedProver::new(vec![1, 2, 3]);
    assert_eq!(fixed.prove(b"anything", &stranger).unwrap(), [1, 2, 3]);
    assert!(!fixed.remove(&stranger));
    let mut keys = Vec::new();
    fixed.get_keys(&mut keys);
    assert!(keys.is_empty());
}

#[test]
fn verify_prover() {
    let a = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    let claim = claim_of(&a);
    let proof = a.prove(b"block", &claim).unwrap();
    // The proof is returned when the verifier accepts it.
    let prover = VerifyProver::new(NativeEcdsaVerifier, proof.clone());
    assert_eq!(prover.prove(b"block", &claim).unwrap(), proof);
    // Over other data it is not a proof.
    assert_eq!(
        prover.prove(b"other", &claim).err().unwrap().to_string(),
        "signature invalid"
    );
    // A claim that names no code has exactly the empty proof (L4 of
    // doc/consensus/header-v2.md): nothing is run, the empty proof is
    // accepted, and a proof of any bytes is refused.
    struct Never;
    impl ProofVerifier for Never {
        fn exec_verify_proof(
            &self,
            _: &psibase::Checksum256,
            _: &Claim,
            _: &[u8],
        ) -> Result<(), Error> {
            panic!("nothing is run for a claim that names no code")
        }
    }
    let none = Claim {
        verifier: Checksum256::default(),
        rawData: vec![],
    };
    assert!(VerifyProver::new(Never, Vec::new())
        .prove(b"block", &none)
        .unwrap()
        .is_empty());
    for bytes in [vec![7u8], vec![0u8], proof.clone()] {
        assert_eq!(
            VerifyProver::new(Never, bytes)
                .prove(b"block", &none)
                .err()
                .unwrap()
                .to_string(),
            psibase::NO_SERVICE_PROOF
        );
    }
    // The verifier is given sha256(data).
    struct Expect(psibase::Checksum256);
    impl ProofVerifier for Expect {
        fn exec_verify_proof(
            &self,
            hash: &psibase::Checksum256,
            _: &Claim,
            _: &[u8],
        ) -> Result<(), Error> {
            assert_eq!(*hash, self.0);
            Ok(())
        }
    }
    VerifyProver::new(Expect(psibase::sha256(b"block")), proof)
        .prove(b"block", &claim)
        .unwrap();
}
