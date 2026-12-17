//! The module's code against ../listing/signer-vectors.json, natively
//! (`cargo test --target <host>` in this directory). The same file through
//! the built signer.wasm is the loader's test (rust/psibase_signer).

use verify_p384_signer::*;

fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn vectors() -> Vec<serde_json::Value> {
    let text = include_str!("../../listing/signer-vectors.json");
    let doc: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(doc["verifier"], "verify-384");
    assert_eq!(doc["version"], VERSION);
    doc["vectors"].as_array().unwrap().clone()
}

#[test]
fn every_vector() {
    let vectors = vectors();
    assert_eq!(vectors.len(), 8);
    for v in &vectors {
        let field = |name: &str| unhex(v[name].as_str().unwrap());
        let (seed, secret, txid) = (field("typeSeed"), field("secret"), field("txid"));
        let seed_array: [u8; SEED_SIZE] = seed.clone().try_into().unwrap();
        assert_eq!(
            secret_of_seed(&seed_array).to_vec(),
            secret,
            "{}",
            v["name"]
        );
        assert_eq!(public_key(&seed).unwrap().to_vec(), field("publicKey"));
        assert_eq!(
            public_key_of_secret(&secret).unwrap().to_vec(),
            field("publicKey")
        );
        assert_eq!(sign(&seed, &txid).unwrap().to_vec(), field("proof"));
        assert_eq!(
            sign_with_secret(&secret, &txid).unwrap().to_vec(),
            field("proof")
        );
    }
}

#[test]
fn refusals() {
    let seed = [7u8; SEED_SIZE];
    let txid = [9u8; TXID_SIZE];
    assert_eq!(public_key(&seed[..63]), Err(Refusal::Seed));
    assert_eq!(public_key(&[0u8; 65]), Err(Refusal::Seed));
    assert_eq!(sign(&seed[..32], &txid), Err(Refusal::Seed));
    assert_eq!(sign(&seed, &txid[..31]), Err(Refusal::Txid));
    assert_eq!(sign(&seed, &[0u8; 48]), Err(Refusal::Txid));
    // the seed is judged before the id
    assert_eq!(sign(&[], &[]), Err(Refusal::Seed));

    let order = unhex(
        "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
    );
    let mut below = order.clone();
    below[47] -= 1;
    assert!(public_key_of_secret(&below).is_ok());
    assert_eq!(public_key_of_secret(&order), Err(Refusal::Secret));
    assert_eq!(public_key_of_secret(&[0u8; 48]), Err(Refusal::Secret));
    assert_eq!(public_key_of_secret(&[0xffu8; 48]), Err(Refusal::Secret));
    assert_eq!(public_key_of_secret(&below[..47]), Err(Refusal::Secret));
    assert_eq!(public_key_of_secret(&[1u8; 49]), Err(Refusal::Secret));
    assert_eq!(sign_with_secret(&order, &txid), Err(Refusal::Secret));
    assert_eq!(sign_with_secret(&below, &txid[..31]), Err(Refusal::Txid));
    assert_eq!(Refusal::Seed as u32, 1);
    assert_eq!(Refusal::Txid as u32, 2);
    assert_eq!(Refusal::NoKey as u32, 3);
    assert_eq!(Refusal::Internal as u32, 4);
    assert_eq!(Refusal::Secret as u32, 5);
}

/// The ends of the reduction: (wide mod (n - 1)) + 1.
#[test]
fn reduction() {
    let order = unhex(
        "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
    );
    let wide = |low: &[u8]| {
        let mut w = [0u8; 72];
        w[72 - low.len()..].copy_from_slice(low);
        w
    };
    let mut one = [0u8; 48];
    one[47] = 1;
    let mut two = one;
    two[47] = 2;
    let mut n_minus_1 = order.clone();
    n_minus_1[47] -= 1;
    let mut n_minus_2 = order.clone();
    n_minus_2[47] -= 2;
    // 0 -> 1
    assert_eq!(reduce([0u8; 72]), one);
    // n - 2 -> n - 1, the largest key
    assert_eq!(reduce(wide(&n_minus_2)).to_vec(), n_minus_1);
    // n - 1 -> 1, n -> 2
    assert_eq!(reduce(wide(&n_minus_1)), one);
    assert_eq!(reduce(wide(&order)), two);
    // every result is a key
    for w in [[0xffu8; 72], wide(&[1, 0, 0]), wide(&order)] {
        assert!(public_key_of_secret(&reduce(w)).is_ok());
    }
}

/// The same input gives the same proof (RFC 6979), and the proof is low-S.
#[test]
fn deterministic_and_low() {
    let half = unhex(
        "7fffffffffffffffffffffffffffffffffffffffffffffffe3b1a6c0fa1b96efac0d06d9245853bd76760cb5666294b9",
    );
    for i in 0..64u8 {
        let seed = [i; SEED_SIZE];
        let txid = [i.wrapping_mul(3); TXID_SIZE];
        let proof = sign(&seed, &txid).unwrap();
        assert_eq!(proof, sign(&seed, &txid).unwrap());
        assert!(proof[48..] <= half[..], "high s");
    }
}
