//! The provers that hold no key, and how a key answers for claims
//! (`Prover.cpp`, `OpenSSLProver.cpp`, `VerifyProver.cpp`).

use psibase::{AccountNumber, Claim, KeyType};
use psinode_prover::*;
use std::sync::Arc;

fn software(service: AccountNumber, key_type: KeyType) -> Arc<SoftwareProver> {
    Arc::new(SoftwareProver::with_key(service, PrivateKey::generate(key_type)).unwrap())
}

#[test]
fn a_key_answers_for_every_verifier_allowed_for_it() {
    let prover = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    let claim = prover.claim();
    assert_eq!(claim.service, psibase::VERIFY_R1);
    // its own claim
    assert_eq!(prover.prove(b"x", &claim).unwrap().len(), 64);
    // the same key registered under the other verifier of its curve
    let other = Claim {
        service: psibase::VERIFY_BR1,
        rawData: claim.rawData.clone(),
    };
    let signature = prover.prove(b"x", &other).unwrap();
    assert_eq!(verify(&claim.rawData, b"x", &signature), Ok(()));
    assert!(prover.remove(&other));
    // not for a service that does not verify this kind of key
    let wrong = Claim {
        service: psibase::VERIFY_K1,
        rawData: claim.rawData.clone(),
    };
    assert!(prover.prove(b"x", &wrong).unwrap().is_empty());
    assert!(!prover.remove(&wrong));
    // not for another key
    let stranger = software(psibase::VERIFY_R1, KeyType::Secp256r1).claim();
    assert!(prover.prove(b"x", &stranger).unwrap().is_empty());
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
        assert_eq!(prover.claim().service, service);
        // a generated key is compressed
        assert!(prover.private_key().compressed());
    }
}

#[test]
fn compound_prover() {
    let a = software(psibase::VERIFY_K1, KeyType::Secp256k1);
    let b = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    let compound = CompoundProver::new();
    assert!(compound.prove(b"x", &a.claim()).unwrap().is_empty());
    compound.add(a.clone());
    compound.add(b.clone());
    let mut claims = Vec::new();
    compound.get_claims(&mut claims);
    assert_eq!(claims, [a.claim(), b.claim()]);
    let mut keys = Vec::new();
    compound.get_claim_keys(&mut keys);
    assert_eq!(keys, [a.claim_key(), b.claim_key()]);
    for prover in [&a, &b] {
        let signature = compound.prove(b"x", &prover.claim()).unwrap();
        assert_eq!(verify(&prover.claim().rawData, b"x", &signature), Ok(()));
    }

    // nested, as the node nests the keys of a PKCS #11 session
    let outer = CompoundProver::new();
    let inner: Arc<dyn Prover> = Arc::new(compound);
    outer.add(inner.clone());
    assert_eq!(outer.prove(b"x", &b.claim()).unwrap().len(), 64);

    // remove by claim never removes the compound itself, only the member
    assert!(!outer.remove(&a.claim()));
    assert!(outer.prove(b"x", &a.claim()).unwrap().is_empty());
    assert_eq!(outer.prove(b"x", &b.claim()).unwrap().len(), 64);
    // remove by identity
    outer.remove_prover(&inner);
    assert!(outer.is_empty());
    assert!(outer.prove(b"x", &b.claim()).unwrap().is_empty());
}

#[test]
fn checked_and_fixed_provers() {
    let a = software(psibase::VERIFY_K1, KeyType::Secp256k1);
    let compound = Arc::new(CompoundProver::new());
    compound.add(a.clone());
    let checked = CheckedProver::new(compound.clone());
    assert_eq!(checked.prove(b"x", &a.claim()).unwrap().len(), 64);
    // A claim with no service needs no proof.
    let none = Claim {
        service: AccountNumber::new(0),
        rawData: vec![],
    };
    assert!(checked.prove(b"x", &none).unwrap().is_empty());
    // No key: the text of the C++ exception, with the claim as JSON
    let stranger = software(psibase::VERIFY_K1, KeyType::Secp256k1).claim();
    let error = checked.prove(b"x", &stranger).err().unwrap().to_string();
    let hex: String = stranger
        .rawData
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    assert_eq!(
        error,
        format!(r#"No key found for {{"service":"verify-k1","rawData":"{hex}"}}"#)
    );
    let mut claims = Vec::new();
    checked.get_claims(&mut claims);
    assert_eq!(claims, [a.claim()]);

    let fixed = FixedProver::new(vec![1, 2, 3]);
    assert_eq!(fixed.prove(b"anything", &stranger).unwrap(), [1, 2, 3]);
    assert!(!fixed.remove(&stranger));
    let mut claims = Vec::new();
    fixed.get_claims(&mut claims);
    assert!(claims.is_empty());
}

#[test]
fn verify_prover() {
    let a = software(psibase::VERIFY_R1, KeyType::Secp256r1);
    let claim = a.claim();
    let proof = a.prove(b"block", &claim).unwrap();
    // The proof is returned when the verifier accepts it.
    let prover = VerifyProver::new(NativeEcdsaVerifier, proof.clone());
    assert_eq!(prover.prove(b"block", &claim).unwrap(), proof);
    // Over other data it is not a proof.
    assert_eq!(
        prover.prove(b"other", &claim).err().unwrap().to_string(),
        "signature invalid"
    );
    // A claim with no service has exactly the empty proof (L4 of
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
            panic!("the verify service must not run for a claim with no service")
        }
    }
    let none = Claim {
        service: AccountNumber::new(0),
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
