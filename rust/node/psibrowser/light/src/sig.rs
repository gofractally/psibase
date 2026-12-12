//! A producer's signature, checked natively.
//!
//! The chain checks a signature by running the verify service its claim
//! names. This program runs no wasm: it knows the two schemes the chain
//! ships, by the service's name, and refuses every other.
//!
//! Both are what `packages/system/VerifyK1/src/VerifyK1.cpp` and
//! `VerifyR1/src/VerifyR1.cpp` say: the claim is exactly the DER
//! SubjectPublicKeyInfo of the curve with a compressed or uncompressed
//! point (no other encoding of the same key); the proof is 64 bytes
//! r || s, the low-S form only; over the 32-byte hash as given.

use relay_core::SignatureCheck;

pub const VERIFY_K1: &str = "verify-k1";
pub const VERIFY_R1: &str = "verify-r1";

// SubjectPublicKeyInfo up to the point: SEQUENCE { SEQUENCE { id-ecPublicKey,
// the curve }, BIT STRING { 00, point } }.
const K1_COMPRESSED: &[u8] = &[0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00];
const K1_UNCOMPRESSED: &[u8] = &[0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00];
const R1_COMPRESSED: &[u8] = &[0x30, 0x39, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x22, 0x00];
const R1_UNCOMPRESSED: &[u8] = &[0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00];

/// The point of a key: exactly one of the two encodings, nothing after it.
fn point<'a>(key: &'a [u8], compressed: &[u8], uncompressed: &[u8]) -> Option<&'a [u8]> {
    if let Some(point) = key.strip_prefix(compressed).filter(|point| point.len() == 33) {
        return matches!(point[0], 0x02 | 0x03).then_some(point);
    }
    let point = key.strip_prefix(uncompressed).filter(|point| point.len() == 65)?;
    (point[0] == 0x04).then_some(point)
}

fn k1(key: &[u8], hash: &[u8; 32], signature: &[u8]) -> Result<(), &'static str> {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    let point = point(key, K1_COMPRESSED, K1_UNCOMPRESSED).ok_or("unsupported public key")?;
    let key = k256::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(|_| "invalid public key")?;
    let signature = k256::ecdsa::Signature::from_slice(signature).map_err(|_| "signature invalid")?;
    if signature.normalize_s().is_some() {
        return Err("signature invalid");
    }
    key.verify_prehash(hash, &signature).map_err(|_| "signature invalid")
}

fn r1(key: &[u8], hash: &[u8; 32], signature: &[u8]) -> Result<(), &'static str> {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    let point = point(key, R1_COMPRESSED, R1_UNCOMPRESSED).ok_or("unsupported public key")?;
    let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(|_| "invalid public key")?;
    let signature = p256::ecdsa::Signature::from_slice(signature).map_err(|_| "signature invalid")?;
    if signature.normalize_s().is_some() {
        return Err("signature invalid");
    }
    key.verify_prehash(hash, &signature).map_err(|_| "signature invalid")
}

/// Whether this program can check signatures of the verify service `name`.
pub fn knows(name: &str) -> bool {
    name == VERIFY_K1 || name == VERIFY_R1
}

/// Checks one signature. `Err` says why not.
pub fn verify(check: &SignatureCheck) -> Result<(), String> {
    let service = check.claim.service.to_string();
    if check.signature.len() != 64 {
        return Err("a producer's signature is not 64 bytes".to_string());
    }
    let result = match service.as_str() {
        VERIFY_K1 => k1(&check.claim.rawData, &check.hash, &check.signature),
        VERIFY_R1 => r1(&check.claim.rawData, &check.hash, &check.signature),
        other => return Err(format!("this program cannot check signatures of the verify service {other}")),
    };
    result.map_err(|why| format!("a producer's signature does not verify ({why})"))
}

/// Checks every signature a proof asked for.
pub fn verify_all(checks: &[SignatureCheck]) -> Result<(), String> {
    checks.iter().try_for_each(verify)
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::Claim;

    fn claim(service: &str, key: Vec<u8>) -> Claim {
        Claim { service: service.parse().unwrap(), rawData: key.into() }
    }

    fn k1_case() -> SignatureCheck {
        use k256::ecdsa::signature::hazmat::PrehashSigner;
        let secret = k256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let hash = [9u8; 32];
        let signature: k256::ecdsa::Signature = secret.sign_prehash(&hash).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        let mut key = K1_COMPRESSED.to_vec();
        key.extend_from_slice(secret.verifying_key().to_encoded_point(true).as_bytes());
        SignatureCheck { hash, claim: claim(VERIFY_K1, key), signature: signature.to_bytes().to_vec() }
    }

    fn r1_case() -> SignatureCheck {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let secret = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let hash = [9u8; 32];
        let signature: p256::ecdsa::Signature = secret.sign_prehash(&hash).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        let mut key = R1_UNCOMPRESSED.to_vec();
        key.extend_from_slice(secret.verifying_key().to_encoded_point(false).as_bytes());
        SignatureCheck { hash, claim: claim(VERIFY_R1, key), signature: signature.to_bytes().to_vec() }
    }

    #[test]
    fn a_true_signature_of_either_curve_verifies() {
        assert_eq!(verify(&k1_case()), Ok(()));
        assert_eq!(verify(&r1_case()), Ok(()));
    }

    #[test]
    fn one_changed_byte_anywhere_does_not() {
        for case in [k1_case(), r1_case()] {
            let mut other = case.clone();
            other.hash[0] ^= 1;
            assert!(verify(&other).is_err(), "another hash");
            for at in [0, 31, 32, 63] {
                let mut other = case.clone();
                other.signature[at] ^= 1;
                assert!(verify(&other).is_err(), "signature byte {at}");
            }
            let mut other = case.clone();
            let last = other.claim.rawData.len() - 1;
            let mut key = other.claim.rawData.to_vec();
            key[last] ^= 1;
            other.claim.rawData = key.into();
            assert!(verify(&other).is_err(), "another key");
        }
    }

    #[test]
    fn the_high_s_twin_of_a_signature_is_refused() {
        let case = k1_case();
        let signature = k256::ecdsa::Signature::from_slice(&case.signature).unwrap();
        let (r, s) = (signature.r(), signature.s());
        let high = k256::ecdsa::Signature::from_scalars(r, -*s).unwrap();
        let mut other = case.clone();
        other.signature = high.to_bytes().to_vec();
        assert!(verify(&other).is_err());
    }

    #[test]
    fn a_key_in_another_encoding_or_for_another_service_is_refused() {
        let case = k1_case();
        // Trailing byte.
        let mut other = case.clone();
        let mut key = other.claim.rawData.to_vec();
        key.push(0);
        other.claim.rawData = key.into();
        assert!(verify(&other).is_err());
        // The K1 key under the R1 service.
        let mut other = case.clone();
        other.claim.service = VERIFY_R1.parse().unwrap();
        assert!(verify(&other).is_err());
        // A service this program does not know.
        let mut other = case.clone();
        other.claim.service = "verify-bls".parse().unwrap();
        assert_eq!(verify(&other), Err("this program cannot check signatures of the verify service verify-bls".to_string()));
        // A signature of another length.
        let mut other = case;
        other.signature.push(0);
        assert!(verify(&other).is_err());
    }
}
