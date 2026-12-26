//! The built service, run as the node runs a verify service: `verifySys`
//! in verify mode with the signed hash, the claim and the proof, and
//! nothing else. (The rules themselves are held to the library's known
//! answers in ../../core/tests/vectors.rs.)

use fn_dsa_comm::shake::SHAKE256;
use fn_dsa_comm::{CryptoRng, RngCore, RngError};
use fn_dsa_kgen::{KeyPairGenerator, KeyPairGenerator512};
use fn_dsa_sign::{
    sign_key_size, signature_size, vrfy_key_size, SigningKey, SigningKey512, DOMAIN_NONE,
    HASH_ID_RAW,
};
use psibase::{account, AccountNumber, Action, MethodNumber, RunMode};

const SERVICE: AccountNumber = account!("verify-fn5");
const ID: [u8; 32] = [0x5a; 32];

/// SHAKE256 of a seed
struct Seeded(SHAKE256);
impl CryptoRng for Seeded {}
impl RngCore for Seeded {
    fn next_u32(&mut self) -> u32 {
        unimplemented!()
    }
    fn next_u64(&mut self) -> u64 {
        unimplemented!()
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        self.0.extract(dest);
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RngError> {
        self.fill_bytes(dest);
        Ok(())
    }
}

/// A key from `seed` and its signature over `message`, with the empty
/// context and no pre-hashing
fn signed(seed: &[u8], message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut sh = SHAKE256::new();
    sh.inject(seed);
    sh.flip();
    let mut rng = Seeded(sh);
    let mut sk = vec![0u8; sign_key_size(9)];
    let mut vk = vec![0u8; vrfy_key_size(9)];
    let mut sig = vec![0u8; signature_size(9)];
    let mut generator = Box::new(KeyPairGenerator512::default());
    generator.keygen(9, &mut rng, &mut sk, &mut vk);
    let mut signing = Box::new(SigningKey512::decode(&sk).unwrap());
    signing
        .sign(&mut rng, &DOMAIN_NONE, &HASH_ID_RAW, message, &mut sig)
        .unwrap();
    (vk, sig)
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

#[psibase::test_case(packages("VerifyFalcon"))]
fn accepts_the_keys_signature_over_the_id_and_refuses_others(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (key, proof) = signed(b"verify-fn5 service test", &ID);
    assert_eq!((key.len(), proof.len()), (897, 666));

    let invalid = "signature invalid";
    let unsupported = "unsupported public key";

    // The key's signature
    assert_eq!(verify(&chain, &ID, &key, &proof), None);

    // Another id
    let mut id = ID;
    id[31] ^= 1;
    refused(verify(&chain, &id, &key, &proof), invalid);
    // One bit of the proof: in its nonce, in its polynomial, and the last
    // (padding)
    for at in [1, 41, 665] {
        let mut changed = proof.clone();
        changed[at] ^= 1;
        refused(verify(&chain, &ID, &key, &changed), invalid);
    }
    // Too short, too long, none
    refused(verify(&chain, &ID, &key, &proof[..665]), invalid);
    let mut long = proof.clone();
    long.push(0);
    refused(verify(&chain, &ID, &key, &long), invalid);
    refused(verify(&chain, &ID, &key, &[]), invalid);
    // Another key
    let (other, _) = signed(b"another key", &ID);
    refused(verify(&chain, &ID, &other, &proof), invalid);
    // A key with a coefficient that is not below the modulus (its first:
    // the 14 bits after the header byte)
    let mut above = key.clone();
    above[1] = 0xff;
    above[2] |= 0x3f;
    refused(verify(&chain, &ID, &above, &proof), "invalid public key");
    // Keys that are not a key of degree 512
    refused(verify(&chain, &ID, &key[..896], &proof), unsupported);
    let mut trailing = key.clone();
    trailing.push(0);
    refused(verify(&chain, &ID, &trailing, &proof), unsupported);
    let mut degree = key.clone();
    degree[0] = 10;
    refused(verify(&chain, &ID, &degree, &proof), unsupported);
    refused(verify(&chain, &ID, &[], &proof), unsupported);
    Ok(())
}

/// The time of a verification, measured only when asked for: build the
/// tests with VERIFY_BENCH_COUNT=1000 in the environment. Each verification
/// is one `verifySys` run in verify mode in a new instance, as the node runs
/// it, so the figure holds the tester's cost of a run too
/// (VerifyP384's tests time verify-r1 the same way).
#[psibase::test_case(packages("VerifyFalcon"))]
fn time_of_a_verification(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let Some(count) = option_env!("VERIFY_BENCH_COUNT") else {
        return Ok(());
    };
    let count: u32 = count.parse().unwrap();
    let (key, proof) = signed(b"verify-fn5 service test", &ID);
    // (the first run compiles or loads the module)
    assert_eq!(verify(&chain, &ID, &key, &proof), None);
    let start = std::time::Instant::now();
    for _ in 0..count {
        assert_eq!(verify(&chain, &ID, &key, &proof), None);
    }
    println!(
        "{SERVICE}: {count} verifications, {:.1} us each",
        start.elapsed().as_secs_f64() * 1e6 / count as f64
    );
    Ok(())
}
