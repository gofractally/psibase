//! P-384 keys as the command line makes and uses them
//! (gofractally/psibase#2554): the key file, the claim, and the signature,
//! held against the rule of the verify-384 service: ECDSA with SHA-384 over
//! the 32 bytes a key signs for a transaction (`signed_hash`,
//! gofractally/psibase#3275), r || s in 96 bytes, low-S, the key a DER
//! SubjectPublicKeyInfo with a compressed or uncompressed point.
#![cfg(not(target_family = "wasm"))]

use p384::ecdsa::signature::Verifier;
use p384::elliptic_curve::scalar::IsHigh;
use psibase::*;
use sha2::{Digest, Sha256};
use std::str::FromStr;

// AlgorithmIdentifier { id-ecPublicKey, secp384r1 }, as verify-384 has it
const ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

fn point_of(spki: &[u8]) -> &[u8] {
    let header = 2 + ALGORITHM.len() + 3;
    assert_eq!(spki[0], 0x30);
    assert_eq!(spki[1] as usize, spki.len() - 2);
    assert_eq!(spki[2..2 + ALGORITHM.len()], ALGORITHM);
    assert_eq!(spki[header - 3], 0x03);
    assert_eq!(spki[header - 2] as usize, spki.len() - header + 1);
    assert_eq!(spki[header - 1], 0x00);
    &spki[header..]
}

/// What the service does with a claim and a proof.
fn verifies(spki: &[u8], id: &[u8; 32], proof: &[u8]) -> bool {
    let Ok(key) = p384::ecdsa::VerifyingKey::from_sec1_bytes(point_of(spki)) else {
        return false;
    };
    let Ok(signature) = p384::ecdsa::Signature::from_slice(proof) else {
        return false;
    };
    proof.len() == 96 && !bool::from(signature.s().is_high()) && key.verify(id, &signature).is_ok()
}

/// The key files of these tests are used through verify-384's signer
/// module as the build made it (PSIBASE_P384_SIGNER, or the module's dist
/// folder in the source tree), as the `psibase` program uses the one that
/// ships with it. No module is a failure, not a skip.
fn with_signer_module() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let source = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/VerifyP384"
        );
        let path = std::env::var("PSIBASE_P384_SIGNER")
            .unwrap_or_else(|_| format!("{source}/signer/dist/signer.wasm"));
        let wasm = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let vectors =
            std::fs::read_to_string(format!("{source}/listing/signer-vectors.json")).unwrap();
        let signer = std::sync::Arc::new(psibase_signer::Signer::load(&wasm, &vectors).unwrap());
        let for_key = signer.clone();
        let module = std::sync::Arc::new(SignerModule {
            public_key_of_secret: Box::new(move |secret| Ok(for_key.public_key_of_secret(secret)?)),
            sign_with_secret: Box::new(move |secret, id| Ok(signer.sign_with_secret(secret, id)?)),
        });
        assert!(set_signer_modules(Box::new(move |verifier| {
            assert_eq!(verifier, VERIFY_384);
            Ok(module.clone())
        })));
    });
}

/// The head these tests sign for: block 387, which names itself.
fn a_head() -> SigningHead {
    let mut id = [0x5a; 32];
    id[..4].copy_from_slice(&387u32.to_be_bytes());
    SigningHead::of_block(
        387,
        &id,
        TimePointSec::from_ticks(1_800_000_000),
        claim_gas::DEFAULT_PAIR,
    )
}

/// The id these tests give a key's claim: what the chain's list says
/// verify-384 holds (tests/claim_ids.rs has the reading).
const CHECKER: CodeId = [0x19, 0x1c, 0x49, 0xb6, 0x48, 0x64, 0xb6, 0xba];

/// What these tests state for the check of one P-384 signature beyond its
/// setup: nothing. The library's table of verifiers has no need for
/// verify-384 (its check is not measured: `psibase::check_need`), so
/// `sign_transaction` signs nothing with such a key, and these tests state
/// a need themselves. No node runs their proofs: the header's budget is
/// here only a part of what is signed.
const NEEDS: [u64; 1] = [0];

/// The claim, the 32 bytes the service is given, and the proof.
fn signed(key: &AnyPrivateKey) -> (Claim, [u8; 32], Vec<u8>) {
    let head = a_head();
    let claim = key_claim(CHECKER, &key.public_key());
    let signed = sign_transaction_stating(
        Transaction::default(),
        &head,
        &[key.checked_by(CHECKER)],
        &NEEDS,
    )
    .unwrap();
    let transaction = psio::to_pssz(&Transaction {
        tapos: Tapos {
            refBlockIndex: head.refBlockIndex,
            claimBudget: claim_gas::budget(head.pair(), &NEEDS).unwrap(),
            ..Tapos::default()
        },
        claims: vec![claim.clone()],
        ..Transaction::default()
    });
    assert_eq!(signed.transaction.bytes(), &transaction[..]);
    let id: [u8; 32] = Sha256::digest(&transaction).into();
    (claim, head.signed_hash(&id), signed.proofs[0].clone().into())
}

/// `psibase key generate --type p384`: a PKCS #8 PEM file that signs for
/// its compressed public key, with a proof the service's rule accepts.
#[test]
fn a_generated_key_signs_what_verify_384_takes() {
    with_signer_module();
    let dir = tempfile::tempdir().unwrap();
    let pem = generate_p384_private_key_pem().unwrap();
    assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----\n"));
    let path = dir.path().join("key.pem");
    std::fs::write(&path, &pem).unwrap();
    let key = AnyPrivateKey::from_str(path.to_str().unwrap()).unwrap();

    let (claim, id, proof) = signed(&key);
    // The claim names the code it was given, and the key is one of the
    // type verify-384 takes.
    assert_eq!(claimed_code_id(&claim), CHECKER);
    assert_eq!(verifier_for(&claim.rawData), Some(VERIFY_384));
    assert_eq!(claim.rawData.len(), 72);
    assert_eq!(point_of(&claim.rawData).len(), 49);
    assert_eq!(proof.len(), 96);
    assert!(verifies(&claim.rawData, &id, &proof));

    // not over another id, and not with a bit of the proof changed
    let mut other = id;
    other[0] ^= 1;
    assert!(!verifies(&claim.rawData, &other, &proof));
    let mut changed = proof.clone();
    changed[95] ^= 1;
    assert!(!verifies(&claim.rawData, &id, &changed));

    // the same key signs the same bytes again (RFC 6979)
    assert_eq!(signed(&key).2, proof);

    // Without a need stated nothing is signed with it: the library has
    // none for verify-384 and guesses none.
    let refused = sign_transaction(
        Transaction::default(),
        &a_head(),
        &[key.checked_by(CHECKER)],
    )
    .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "what a check by verify-384 needs is not measured yet"
    );

    // As a public key (-k) the file's key is the same key, with the
    // default verifier of its type, and no other verifier is allowed for
    // it.
    let public = dir.path().join("key.pub");
    std::fs::write(&public, public_key_pem(&claim.rawData)).unwrap();
    let public = public.to_str().unwrap();
    let key = AnyPublicKey::from_str(public).unwrap();
    assert_eq!(key.key.service, VERIFY_384);
    assert_eq!(key.key.rawData, claim.rawData);
    assert!(key.has_default_verifier());
    assert_eq!(verifier_for(&claim.rawData), Some(VERIFY_384));
    assert_eq!(key_type(&claim.rawData), Some(KeyType::Secp384r1));
    assert!(AnyPublicKey::from_str(&format!("verify-r1={public}")).is_err());
    assert!(AnyPublicKey::from_str(&format!("verify-384={public}")).is_ok());
}

/// One fixed key, both forms of its point: the file's form is the claim's
/// form, the proof is the same and is low-S, and a file whose public key is
/// not the private key's is refused.
#[test]
fn a_fixed_key_in_both_forms_of_its_point() {
    with_signer_module();
    let secret = [0x5au8; 48];
    let dir = tempfile::tempdir().unwrap();
    let mut proofs = vec![];
    for (compressed, size) in [(true, 49), (false, 97)] {
        let pem = p384_private_key_pem(&secret, compressed).unwrap();
        let path = dir.path().join(format!("key-{compressed}.pem"));
        std::fs::write(&path, &pem).unwrap();
        let key = AnyPrivateKey::from_str(path.to_str().unwrap()).unwrap();
        let (claim, id, proof) = signed(&key);
        assert_eq!(point_of(&claim.rawData).len(), size);
        assert!(verifies(&claim.rawData, &id, &proof));
        proofs.push((claim.rawData.len(), proof));
    }
    assert_eq!(proofs[0].0, 72);
    assert_eq!(proofs[1].0, 120);
    // (the claim is part of what is signed, so the two proofs differ)
    assert_ne!(proofs[0].1, proofs[1].1);

    // many messages: every proof is low-S
    let key_pem = p384_private_key_pem(&secret, true).unwrap();
    let path = dir.path().join("many.pem");
    std::fs::write(&path, key_pem).unwrap();
    let key = AnyPrivateKey::from_str(path.to_str().unwrap()).unwrap();
    for i in 0..64u32 {
        let trx = Transaction {
            tapos: Tapos {
                expiration: TimePointSec::from_ticks(i as i64),
                ..Tapos::default()
            },
            ..Transaction::default()
        };
        let head = a_head();
        let signed =
            sign_transaction_stating(trx, &head, &[key.checked_by(CHECKER)], &NEEDS).unwrap();
        let id: [u8; 32] = Sha256::digest(signed.transaction.bytes()).into();
        let proof: Vec<u8> = signed.proofs[0].clone().into();
        assert!(verifies(&key.public_key(), &head.signed_hash(&id), &proof), "message {i}");
    }

    // 0 and a too-short secret are not keys
    assert!(p384_private_key_pem(&[0u8; 48], true).is_err());
    assert!(p384_private_key_pem(&[1u8; 32], true).is_err());
}
