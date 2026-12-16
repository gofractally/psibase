//! The built service, run as the node runs a verify service: `verifySys`
//! in verify mode with the transaction id, the claim and the proof, and
//! nothing else. (The rules themselves are held to the published vectors in
//! ../../core/tests/vectors.rs.)

use p384::ecdsa::signature::Signer;
use p384::ecdsa::{Signature, SigningKey};
use psibase::{account, AccountNumber, Action, Claim, MethodNumber, RunMode};

const SERVICE: AccountNumber = account!("verify-384");
const ID: [u8; 32] = [0x5a; 32];

// AlgorithmIdentifier { id-ecPublicKey, secp384r1 }
const ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

fn spki(point: &[u8]) -> Vec<u8> {
    let mut key = vec![0x30, (ALGORITHM.len() + 3 + point.len()) as u8];
    key.extend_from_slice(&ALGORITHM);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

/// What the service answered: nothing, or the text it refused with
fn verify(chain: &psibase::Chain, id: &[u8; 32], key: &[u8], proof: &[u8]) -> Option<String> {
    let trace = chain.run_action(
        RunMode::VERIFY,
        true,
        Action {
            sender: AccountNumber::default(),
            service: SERVICE,
            method: MethodNumber::from("verifySys"),
            rawData: psio::to_pssz(&(
                *id,
                Claim {
                    service: SERVICE,
                    rawData: key.to_vec(),
                },
                proof.to_vec(),
            ))
            .into(),
        },
    );
    trace
        .error
        .map(|text| String::from_utf8_lossy(text.as_bytes()).into_owned())
}

fn refused(answer: Option<String>, text: &str) {
    let answer = answer.expect("accepted");
    assert!(answer.contains(text), "{answer:?} is not {text:?}");
}

#[psibase::test_case(packages("VerifyP384"))]
fn accepts_the_keys_signature_over_the_id_and_refuses_others(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let signing = SigningKey::from_slice(&[7u8; 48]).unwrap();
    let signature: Signature = signing.sign(&ID);
    let signature = signature.normalize_s().unwrap_or(signature);
    let high = Signature::from_scalars(signature.r(), -*signature.s()).unwrap();
    let proof = signature.to_bytes().to_vec();
    let point = signing.verifying_key().to_encoded_point(false);
    let key = spki(point.as_bytes());
    let compressed = spki(signing.verifying_key().to_encoded_point(true).as_bytes());

    let invalid = "signature invalid";
    let unsupported = "unsupported public key";

    // The key's signature, with either form of the key
    assert_eq!(verify(&chain, &ID, &key, &proof), None);
    assert_eq!(verify(&chain, &ID, &compressed, &proof), None);

    // Another id
    let mut id = ID;
    id[31] ^= 1;
    refused(verify(&chain, &id, &key, &proof), invalid);
    // One bit of the proof: its first byte, and its last
    for at in [0, 95] {
        let mut changed = proof.clone();
        changed[at] ^= 1;
        refused(verify(&chain, &ID, &key, &changed), invalid);
    }
    // The same signature with n - s
    refused(verify(&chain, &ID, &key, &high.to_bytes()), invalid);
    // Too short, too long, none
    refused(verify(&chain, &ID, &key, &proof[..95]), invalid);
    let mut long = proof.clone();
    long.push(0);
    refused(verify(&chain, &ID, &key, &long), invalid);
    refused(verify(&chain, &ID, &key, &[]), invalid);
    // Another key
    let other = SigningKey::from_slice(&[8u8; 48]).unwrap();
    let other = spki(other.verifying_key().to_encoded_point(false).as_bytes());
    refused(verify(&chain, &ID, &other, &proof), invalid);
    // A point that is not on the curve
    let mut off = key.clone();
    *off.last_mut().unwrap() ^= 1;
    refused(verify(&chain, &ID, &off, &proof), "invalid public key");
    // Keys that are not a SubjectPublicKeyInfo of this curve
    refused(verify(&chain, &ID, &key[..119], &proof), unsupported);
    let mut trailing = key.clone();
    trailing.push(0);
    refused(verify(&chain, &ID, &trailing, &proof), unsupported);
    refused(verify(&chain, &ID, point.as_bytes(), &proof), unsupported);
    refused(verify(&chain, &ID, &[], &proof), unsupported);
    Ok(())
}

/// The time of a verification, measured only when asked for: build the
/// tests with VERIFY_BENCH_COUNT=1000 in the environment. Each verification
/// is one `verifySys` run in verify mode in a new instance, as the node runs
/// it, so the figure holds the tester's cost of a run too; verify-r1 and
/// verify-br1 (the C++ services of the tester's packages) are timed the same
/// way beside it, for the proportion.
#[psibase::test_case(packages("VerifyP384"))]
fn time_of_a_verification(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let Some(count) = option_env!("VERIFY_BENCH_COUNT") else {
        return Ok(());
    };
    let count: u32 = count.parse().unwrap();
    let run = |service: AccountNumber, key: &[u8], proof: &[u8]| {
        let action = || Action {
            sender: AccountNumber::default(),
            service,
            method: MethodNumber::from("verifySys"),
            rawData: psio::to_pssz(&(
                ID,
                Claim {
                    service,
                    rawData: key.to_vec(),
                },
                proof.to_vec(),
            ))
            .into(),
        };
        // (the first run compiles or loads the module)
        assert!(chain
            .run_action(RunMode::VERIFY, true, action())
            .error
            .is_none());
        let start = std::time::Instant::now();
        for _ in 0..count {
            assert!(chain
                .run_action(RunMode::VERIFY, true, action())
                .error
                .is_none());
        }
        println!(
            "{service}: {count} verifications, {:.1} us each",
            start.elapsed().as_secs_f64() * 1e6 / count as f64
        );
    };

    let signing = SigningKey::from_slice(&[7u8; 48]).unwrap();
    let signature: Signature = signing.sign(&ID);
    let signature = signature.normalize_s().unwrap_or(signature);
    let point = signing.verifying_key().to_encoded_point(false);
    run(SERVICE, &spki(point.as_bytes()), &signature.to_bytes());

    {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let signing = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let signature: p256::ecdsa::Signature = signing.sign_prehash(&ID).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        let point = signing.verifying_key().to_encoded_point(false);
        // SubjectPublicKeyInfo { id-ecPublicKey, prime256v1 }
        let mut key = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        key.extend_from_slice(point.as_bytes());
        run(account!("verify-r1"), &key, &signature.to_bytes());
        run(account!("verify-br1"), &key, &signature.to_bytes());
    }
    Ok(())
}
