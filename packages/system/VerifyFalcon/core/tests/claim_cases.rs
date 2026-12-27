//! THE CASES THE NODE'S MEASUREMENTS GIVE THE BUILT SERVICE: what the
//! `verify-fn5` service is asked in a claim's run (the 32 bytes that were
//! signed, the key, the proof) and what it must answer, written as a file
//! for the node's own tests, which run the built module as the node runs a
//! claim's code and have no signer for this scheme.
//!
//! What a case must answer is what `verify_falcon_core::verify` answers
//! here, natively: the node's test holds the built module to the same.
//!
//! Not in the set (ignored): it writes the file the environment names and
//! holds no rule.
//! `CLAIM_CASES_OUT=<file> cargo test --target <host> -p verify-falcon-core --test claim_cases -- --ignored`

use fn_dsa_comm::shake::SHAKE256;
use fn_dsa_comm::{CryptoRng, RngCore, RngError};
use fn_dsa_kgen::{KeyPairGenerator, KeyPairGeneratorStandard};
use fn_dsa_sign::{
    sign_key_size, signature_size, vrfy_key_size, SigningKey, SigningKeyStandard, DOMAIN_NONE,
    HASH_ID_RAW,
};
use fn_dsa_vrfy::DomainContext;
use std::fmt::Write;
use verify_falcon_core::verify;

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// SHAKE256 of a seed
struct Seeded(SHAKE256);
impl Seeded {
    fn new(seed: &[u8]) -> Seeded {
        let mut sh = SHAKE256::new();
        sh.inject(seed);
        sh.flip();
        Seeded(sh)
    }
}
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

/// A key of degree 2^logn from `seed`, and its signature over `message`
/// with `context`, not pre-hashed
fn signed(logn: u32, seed: &[u8], context: &[u8], message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut rng = Seeded::new(seed);
    let mut sk = vec![0u8; sign_key_size(logn)];
    let mut vk = vec![0u8; vrfy_key_size(logn)];
    let mut sig = vec![0u8; signature_size(logn)];
    KeyPairGeneratorStandard::default().keygen(logn, &mut rng, &mut sk, &mut vk);
    let mut signing = SigningKeyStandard::decode(&sk).unwrap();
    let context = if context.is_empty() {
        DOMAIN_NONE
    } else {
        DomainContext(context)
    };
    signing
        .sign(&mut rng, &context, &HASH_ID_RAW, message, &mut sig)
        .unwrap();
    (vk, sig)
}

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
}

#[test]
#[ignore]
fn write_the_cases_of_a_claims_run() {
    let out = std::env::var_os("CLAIM_CASES_OUT").expect("CLAIM_CASES_OUT names the file");
    let mut cases = Cases(Vec::new());
    let id = |seed: u8| -> [u8; 32] {
        std::array::from_fn(|i| {
            seed.wrapping_mul(31)
                .wrapping_add((i as u8).wrapping_mul(7))
        })
    };

    // Eight keys, each over its own 32 bytes
    let made: Vec<([u8; 32], Vec<u8>, Vec<u8>)> = (1..=8u8)
        .map(|seed| {
            let id = id(seed);
            let (key, proof) = signed(9, format!("claim case key {seed}").as_bytes(), b"", &id);
            (id, key, proof)
        })
        .collect();
    for (i, (id, key, proof)) in made.iter().enumerate() {
        let other = &made[(i + 1) % made.len()];
        cases.add("accepted", id, key, proof, Some(true));
        cases.add("refused: another hash", &other.0, key, proof, Some(false));
        cases.add("refused: another key", id, &other.1, proof, Some(false));
    }

    // What the service's own test refuses (../../service/src/tests.rs)
    let (id, key, proof) = &made[0];
    for (kind, at) in [
        ("refused: one bit of the nonce", 1),
        ("refused: one bit of the polynomial", 41),
        ("refused: one bit of the padding", 665),
    ] {
        let mut changed = proof.clone();
        changed[at] ^= 1;
        cases.add(kind, id, key, &changed, Some(false));
    }
    cases.add(
        "refused: a proof one byte short",
        id,
        key,
        &proof[..665],
        Some(false),
    );
    let mut long = proof.clone();
    long.push(0);
    cases.add(
        "refused: a proof one byte long",
        id,
        key,
        &long,
        Some(false),
    );
    cases.add("refused: no proof", id, key, &[], Some(false));
    let mut above = key.clone();
    above[1] = 0xff;
    above[2] |= 0x3f;
    cases.add(
        "refused: a key with a coefficient not below the modulus",
        id,
        &above,
        proof,
        Some(false),
    );
    cases.add(
        "refused: a key one byte short",
        id,
        &key[..896],
        proof,
        Some(false),
    );
    let mut trailing = key.clone();
    trailing.push(0);
    cases.add(
        "refused: a key one byte long",
        id,
        &trailing,
        proof,
        Some(false),
    );
    let mut degree = key.clone();
    degree[0] = 10;
    cases.add(
        "refused: a key that says another degree",
        id,
        &degree,
        proof,
        Some(false),
    );
    cases.add("refused: no key", id, &[], proof, Some(false));

    // A key and a signature of FN-DSA-1024, valid as such
    let (key_1024, proof_1024) = signed(10, b"another degree", b"", id);
    cases.add(
        "refused: a key and a signature of degree 1024",
        id,
        &key_1024,
        &proof_1024,
        Some(false),
    );

    // The verifier crate's own known answer (tests/data/SOURCES.md): a
    // signature over another message with a context, so no signature over
    // these 32 bytes
    let text = std::fs::read_to_string(format!(
        "{}/tests/data/fn_dsa_vrfy_kat_512.txt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let field = |name: &str| {
        let line = text
            .lines()
            .find(|line| line.starts_with(&format!("{name} = ")))
            .unwrap();
        hex(&line[name.len() + 3..])
    };
    cases.add(
        "refused: the library's known answer, which signs another message",
        id,
        &field("vk"),
        &field("sig"),
        Some(false),
    );
    // Signatures with a context, and over a longer message that begins
    // with these 32 bytes
    let seed = b"claim case key 1";
    let (with_context, proof) = signed(9, seed, b"context", id);
    assert_eq!(&with_context, key);
    cases.add(
        "refused: a signature with a context",
        id,
        key,
        &proof,
        Some(false),
    );
    let mut longer = id.to_vec();
    longer.push(id[0]);
    let (_, proof) = signed(9, seed, b"", &longer);
    cases.add(
        "refused: a signature over a longer message",
        id,
        key,
        &proof,
        Some(false),
    );

    std::fs::write(&out, format!("[\n{}\n]\n", cases.0.join(",\n"))).unwrap();
    println!("{} cases written", cases.0.len());
}
