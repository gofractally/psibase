//! The built service, run as the node runs a verify service: `verifySys`
//! in verify mode with the signed hash, the claim and the proof, and
//! nothing else. (The rules themselves are held to the published vectors in
//! ../../core/tests/vectors.rs.)

use ml_dsa::{ExpandedSigningKey, MlDsa44, MlDsa65, MlDsaParams};
use psibase::{account, AccountNumber, Action, MethodNumber, RunMode};
use verify_mldsa_core::{SPKI_44, SPKI_65};

const SERVICE: AccountNumber = account!("verify-mld");
const ID: [u8; 32] = [0x5a; 32];

/// The claim of the key made from `seed` (`prefix` and the public key) and
/// its signature (deterministic) over `message`, with the empty context
fn signed<P: MlDsaParams>(prefix: &[u8; 22], seed: u8, message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let key = Box::new(ExpandedSigningKey::<P>::from_seed(&[seed; 32].into()));
    let signature = key.sign_deterministic(message, b"").unwrap();
    (
        [&prefix[..], &key.verifying_key().encode()[..]].concat(),
        signature.encode().to_vec(),
    )
}

/// What the service answered: nothing, or the text it refused with.
///
/// In verify mode the node finds code by its id and never by an account
/// (a claim's code, doc/consensus/claims-build.md, 3.2): so the action and
/// the claim name the id of the code the service's account holds on this
/// chain, read from the chain. The account's number in that place is
/// refused before any code runs.
fn verify(chain: &psibase::Chain, id: &[u8; 32], key: &[u8], proof: &[u8]) -> Option<String> {
    let checker = chain
        .code_id_of(SERVICE)
        .expect("the verify service holds code on this chain");
    let claim = psibase::key_claim(checker, key);
    let trace = chain.run_action(
        RunMode::VERIFY,
        true,
        Action {
            sender: AccountNumber::default(),
            service: claim.service,
            method: MethodNumber::from("verifySys"),
            rawData: psio::to_pssz(&(*id, claim, proof.to_vec())).into(),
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

#[psibase::test_case(packages("VerifyMlDsa"))]
fn accepts_the_keys_signature_over_the_id_and_refuses_others(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let invalid = "signature invalid";
    let unsupported = "unsupported public key";
    let sets = [
        (
            signed::<MlDsa44>(&SPKI_44, 7, &ID),
            signed::<MlDsa44>(&SPKI_44, 8, &ID),
        ),
        (
            signed::<MlDsa65>(&SPKI_65, 7, &ID),
            signed::<MlDsa65>(&SPKI_65, 8, &ID),
        ),
    ];
    for ((key, proof), (other, _)) in &sets {
        // The key's signature
        assert_eq!(verify(&chain, &ID, key, proof), None);

        // Another id
        let mut id = ID;
        id[31] ^= 1;
        refused(verify(&chain, &id, key, proof), invalid);
        // One bit of the proof: its first byte, one of the response, its last
        for at in [0, 1000, proof.len() - 1] {
            let mut changed = proof.clone();
            changed[at] ^= 1;
            refused(verify(&chain, &ID, key, &changed), invalid);
        }
        // Too short, too long, none
        refused(verify(&chain, &ID, key, &proof[..proof.len() - 1]), invalid);
        let mut long = proof.clone();
        long.push(0);
        refused(verify(&chain, &ID, key, &long), invalid);
        refused(verify(&chain, &ID, key, &[]), invalid);
        // Another key
        refused(verify(&chain, &ID, other, proof), invalid);
        // Keys that are not a SubjectPublicKeyInfo of a parameter set
        refused(
            verify(&chain, &ID, &key[..key.len() - 1], proof),
            unsupported,
        );
        let mut trailing = key.clone();
        trailing.push(0);
        refused(verify(&chain, &ID, &trailing, proof), unsupported);
        refused(verify(&chain, &ID, &key[22..], proof), unsupported);
        refused(verify(&chain, &ID, &[], proof), unsupported);
    }
    // A signature of the other parameter set
    refused(verify(&chain, &ID, &sets[0].0 .0, &sets[1].0 .1), invalid);
    refused(verify(&chain, &ID, &sets[1].0 .0, &sets[0].0 .1), invalid);
    Ok(())
}

/// The time of a verification, measured only when asked for: build the
/// tests with VERIFY_BENCH_COUNT=1000 in the environment. Each verification
/// is one `verifySys` run in verify mode in a new instance, as the node runs
/// it, so the figure holds the tester's cost of a run too
/// (VerifyP384's tests time verify-r1 the same way).
#[psibase::test_case(packages("VerifyMlDsa"))]
fn time_of_a_verification(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let Some(count) = option_env!("VERIFY_BENCH_COUNT") else {
        return Ok(());
    };
    let count: u32 = count.parse().unwrap();
    for (name, (key, proof)) in [
        ("ML-DSA-44", signed::<MlDsa44>(&SPKI_44, 7, &ID)),
        ("ML-DSA-65", signed::<MlDsa65>(&SPKI_65, 7, &ID)),
    ] {
        // (the first run compiles or loads the module)
        assert_eq!(verify(&chain, &ID, &key, &proof), None);
        let start = std::time::Instant::now();
        for _ in 0..count {
            assert_eq!(verify(&chain, &ID, &key, &proof), None);
        }
        println!(
            "{SERVICE} {name}: {count} verifications, {:.1} us each",
            start.elapsed().as_secs_f64() * 1e6 / count as f64
        );
    }
    Ok(())
}
