//! Every proof of the signer module's vectors (../listing/signer-vectors.json,
//! what a loader checks a fetched signer.wasm against) is one this service
//! accepts, and its other form (r, n - s) is one it refuses.

use verify_p384_core::{verify, Error};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

// n - s, big-endian
fn negate(s: &[u8]) -> Vec<u8> {
    let order = unhex(
        "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
    );
    let mut out = vec![0u8; 48];
    let mut borrow = 0i16;
    for i in (0..48).rev() {
        let d = order[i] as i16 - s[i] as i16 - borrow;
        borrow = (d < 0) as i16;
        out[i] = (d + 256 * borrow) as u8;
    }
    out
}

#[test]
fn signer_vectors_verify() {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../listing/signer-vectors.json")).unwrap();
    let vectors = doc["vectors"].as_array().unwrap();
    assert!(!vectors.is_empty());
    for v in vectors {
        let field = |name: &str| unhex(v[name].as_str().unwrap());
        let key = field("publicKey");
        let txid: [u8; 32] = field("txid").try_into().unwrap();
        let proof = field("proof");
        assert_eq!(key.len(), 72);
        assert_eq!(verify(&key, &txid, &proof), Ok(()), "{}", v["name"]);

        let mut high = proof[..48].to_vec();
        high.extend(negate(&proof[48..]));
        assert_eq!(verify(&key, &txid, &high), Err(Error::InvalidSignature));
        let mut other = txid;
        other[0] ^= 1;
        assert_eq!(verify(&key, &other, &proof), Err(Error::InvalidSignature));
    }
}
