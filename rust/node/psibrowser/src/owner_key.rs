//! Native owner signatures over approval messages constructed by the client.
//! No web-facing signing interface. The caller owns (and wipes) its input
//! buffers. RustCrypto signing keys erase their scalar on drop.
use k256::{ecdsa as k1, pkcs8::DecodePrivateKey};
use p256::ecdsa as r1;
use psibase::{ec_point, KeyType};
use psibase_vault::derivation;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use k1::signature::{DigestSigner, DigestVerifier};

const INVALID: &str = "Invalid owner public key for this verifier";
const MISMATCH: &str = "The signing key does not match the enrolled owner";
const FAILED: &str = "Could not sign this approval";

enum Owner {
    K1(k1::VerifyingKey),
    R1(r1::VerifyingKey),
}

// Require the exact chain DER structure and a valid point on the named
// curve. Both compressed chain keys and ordinary uncompressed SPKIs occur.
fn owner(verifier: &str, spki: &[u8]) -> Result<Owner, String> {
    let curve = match verifier {
        "verify-k1" => KeyType::Secp256k1,
        "verify-r1" => KeyType::Secp256r1,
        _ => return Err("Unsupported owner verifier".into()),
    };
    let point = ec_point(spki, curve).ok_or(INVALID)?;
    if !matches!((point[0], point.len()), (2 | 3, 33) | (4, 65)) {
        return Err(INVALID.into());
    }
    match curve {
        KeyType::Secp256k1 => k1::VerifyingKey::from_sec1_bytes(point).map(Owner::K1),
        KeyType::Secp256r1 => r1::VerifyingKey::from_sec1_bytes(point).map(Owner::R1),
        _ => return Err(INVALID.into()),
    }
    .map_err(|_| INVALID.to_string())
}

pub fn validate(verifier: &str, spki: &[u8]) -> Result<(), String> {
    owner(verifier, spki).map(|_| ())
}

/// Only the canonical low-S P1363 encoding of ECDSA over SHA-256 is accepted.
pub fn verify(verifier: &str, spki: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if signature.len() != 64 {
        return false;
    }
    let digest = Sha256::new_with_prefix(message);
    match owner(verifier, spki) {
        Ok(Owner::K1(key)) => k1::Signature::from_slice(signature)
            .is_ok_and(|s| s.normalize_s().is_none() && key.verify_digest(digest, &s).is_ok()),
        Ok(Owner::R1(key)) => r1::Signature::from_slice(signature)
            .is_ok_and(|s| s.normalize_s().is_none() && key.verify_digest(digest, &s).is_ok()),
        Err(_) => false,
    }
}

fn private<T: DecodePrivateKey>(bytes: &[u8]) -> Result<T, String> {
    const ERROR: &str = "Expected a matching unencrypted PKCS#8 owner key";
    if bytes.starts_with(b"-----BEGIN PRIVATE KEY-----") {
        T::from_pkcs8_pem(std::str::from_utf8(bytes).map_err(|_| ERROR)?)
    } else {
        T::from_pkcs8_der(bytes)
    }
    .map_err(|_| ERROR.to_string())
}

fn sign_k1(
    expected: &k1::VerifyingKey,
    message: &[u8],
    key: k1::SigningKey,
) -> Result<Vec<u8>, String> {
    if key.verifying_key() != expected {
        return Err(MISMATCH.into());
    }
    let sig: k1::Signature = key
        .try_sign_digest(Sha256::new_with_prefix(message))
        .map_err(|_| FAILED)?;
    Ok(sig.normalize_s().unwrap_or(sig).to_bytes().to_vec())
}

/// The native file picker supplies the bytes. No key path or key material
/// passes through the page.
pub fn sign_file(
    verifier: &str,
    spki: &[u8],
    message: &[u8],
    key_bytes: &[u8],
) -> Result<Vec<u8>, String> {
    match owner(verifier, spki)? {
        Owner::K1(expected) => sign_k1(&expected, message, private(key_bytes)?),
        Owner::R1(expected) => {
            let key: r1::SigningKey = private(key_bytes)?;
            if key.verifying_key() != &expected {
                return Err(MISMATCH.into());
            }
            let sig: r1::Signature = key
                .try_sign_digest(Sha256::new_with_prefix(message))
                .map_err(|_| FAILED)?;
            Ok(sig.normalize_s().unwrap_or(sig).to_bytes().to_vec())
        }
    }
}

/// Existing hosted passkey accounts use the Suite 3 K1 owner. The passkey's
/// own P-256 credential and the account's active key have different roles.
pub fn sign_passkey(
    spki: &[u8],
    message: &[u8],
    answer: &[u8; 32],
    chain: &[u8; 32],
    account: u64,
    seq: u64,
) -> Result<Vec<u8>, String> {
    let Owner::K1(expected) = owner("verify-k1", spki)? else {
        return Err(INVALID.into());
    };
    let secret = Zeroizing::new(derivation::passkey_secret(answer));
    let root = Zeroizing::new(derivation::passkey_root(chain, &secret));
    let seed = Zeroizing::new(derivation::owner_seed(chain, &root, account, seq));
    let scalar = Zeroizing::new(derivation::k1_private_key(chain, &seed));
    let key = k1::SigningKey::from_slice(&scalar[..]).map_err(|_| FAILED)?;
    sign_k1(&expected, message, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
    use psibase::files_format::{digest_of_hex, unhex};

    const MESSAGE: &[u8] = b"test-only approval\0vault\0release 3";
    // The chain SPKI headers for compressed points.
    const K1: &str = "3036301006072a8648ce3d020106052b8104000a032200";
    const R1: &str = "3039301306072a8648ce3d020106082a8648ce3d030107032200";

    fn compressed(header: &str, point: &[u8]) -> Vec<u8> {
        [unhex(header).unwrap().as_slice(), point].concat()
    }

    #[test]
    fn both_curves_and_both_encodings_bind_signatures_to_the_expected_key_and_message() {
        let k = k1::SigningKey::from_slice(&[7; 32]).unwrap();
        let r = r1::SigningKey::from_slice(&[8; 32]).unwrap();
        for (verifier, header, public, point, der, pem) in [
            (
                "verify-k1",
                K1,
                k.verifying_key().to_public_key_der().unwrap(),
                k.verifying_key().to_encoded_point(true).as_bytes().to_vec(),
                k.to_pkcs8_der().unwrap(),
                k.to_pkcs8_pem(LineEnding::LF).unwrap(),
            ),
            (
                "verify-r1",
                R1,
                r.verifying_key().to_public_key_der().unwrap(),
                r.verifying_key().to_encoded_point(true).as_bytes().to_vec(),
                r.to_pkcs8_der().unwrap(),
                r.to_pkcs8_pem(LineEnding::CRLF).unwrap(),
            ),
        ] {
            let short = compressed(header, &point);
            let signature = sign_file(verifier, &short, MESSAGE, der.as_bytes()).unwrap();
            assert_eq!(signature.len(), 64);
            assert_eq!(
                sign_file(verifier, public.as_bytes(), MESSAGE, pem.as_bytes()).unwrap(),
                signature
            );
            for spki in [short.as_slice(), public.as_bytes()] {
                assert!(validate(verifier, spki).is_ok());
                assert!(verify(verifier, spki, MESSAGE, &signature));
                assert!(!verify(verifier, spki, b"other release", &signature));
                assert!(!verify(verifier, spki, MESSAGE, &signature[..63]));
                assert!(!verify(verifier, spki, MESSAGE, &[0; 64]));
                let mut changed = signature.clone();
                changed[1] ^= 1;
                assert!(!verify(verifier, spki, MESSAGE, &changed));
            }
            assert!(sign_file(verifier, &short, MESSAGE, b"invalid").is_err());
            assert!(sign_file(verifier, &short, MESSAGE, &[7; 32]).is_err());
        }
        let other = k1::SigningKey::from_slice(&[9; 32]).unwrap();
        let key = k.verifying_key().to_public_key_der().unwrap();
        assert!(sign_file(
            "verify-k1",
            key.as_bytes(),
            MESSAGE,
            other.to_pkcs8_der().unwrap().as_bytes()
        )
        .is_err());
        assert!(sign_file(
            "verify-k1",
            key.as_bytes(),
            MESSAGE,
            r.to_pkcs8_der().unwrap().as_bytes()
        )
        .is_err());
    }

    #[test]
    fn accepts_only_canonical_p1363_over_a_single_sha256_digest() {
        use r1::signature::hazmat::PrehashVerifier;

        let key = r1::SigningKey::from_slice(&[8; 32]).unwrap();
        let public = key.verifying_key();
        let spki = public.to_public_key_der().unwrap();
        // P-256 permits either S value. Find a reproducible library signature
        // that needs normalization to exercise the stricter approval policy.
        let (message, raw, canonical) = (0u8..=255)
            .find_map(|i| {
                let message = [i];
                let raw: r1::Signature = key
                    .try_sign_digest(Sha256::new_with_prefix(message))
                    .unwrap();
                raw.normalize_s().map(|s| (message, raw, s))
            })
            .unwrap();
        let digest = Sha256::digest(message);
        public.verify_prehash(&digest, &raw).unwrap();
        public.verify_prehash(&digest, &canonical).unwrap();
        let check = |bytes: &[u8]| verify("verify-r1", spki.as_bytes(), &message, bytes);
        assert!(check(&canonical.to_bytes()));
        assert!(!check(&raw.to_bytes()));
        assert!(!check(canonical.to_der().as_bytes()));
        let der = key.to_pkcs8_der().unwrap();
        let signed = sign_file("verify-r1", spki.as_bytes(), &message, der.as_bytes()).unwrap();
        assert_eq!(signed, canonical.to_bytes().to_vec());
    }

    #[test]
    fn rejects_unknown_verifiers_and_invalid_spki() {
        let r = r1::SigningKey::from_slice(&[8; 32]).unwrap();
        let point = r.verifying_key().to_encoded_point(true);
        let spki = compressed(R1, point.as_bytes());
        for bad in ["verify-br1", "verify-k1", "verify-384", "other", ""] {
            assert!(validate(bad, &spki).is_err());
        }
        assert!(validate("verify-r1", point.as_bytes()).is_err());
        assert!(validate("verify-r1", &compressed(R1, &[0; 33])).is_err());
        assert!(validate("verify-r1", &compressed(R1, &[4; 33])).is_err());
        let mut off_curve = [255; 33];
        off_curve[0] = 2;
        assert!(validate("verify-r1", &compressed(R1, &off_curve)).is_err());
        let mut trailing = spki;
        trailing.push(0);
        assert!(validate("verify-r1", &trailing).is_err());
    }

    #[test]
    fn passkey_matches_browser_owner_vectors_including_a_large_sequence() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../packages/user/Vault/vectors/derivation-v3.json"
        ))
        .unwrap();
        assert_eq!(data["suite"], 3);
        let cases = data["passkeys"].as_array().unwrap();
        assert!(cases.len() >= 2);
        for case in cases {
            let text = |name: &str| case[name].as_str().unwrap();
            let account = psibase::AccountNumber::from_exact(text("account"))
                .unwrap()
                .value;
            let seq: u64 = text("ownerSeq").parse().unwrap();
            let chain = digest_of_hex(text("chainId")).unwrap();
            let answer = digest_of_hex(text("answer")).unwrap();
            let owner = compressed(K1, &unhex(text("ownerPublicKey")).unwrap());
            let active = compressed(K1, &unhex(text("activePublicKey")).unwrap());
            let sign = |key: &[u8], chain: &[u8; 32], account, seq| {
                sign_passkey(key, MESSAGE, &answer, chain, account, seq)
            };
            let sig = sign(&owner, &chain, account, seq).unwrap();
            assert!(verify("verify-k1", &owner, MESSAGE, &sig));
            assert!(!verify("verify-k1", &active, MESSAGE, &sig));
            assert!(sign(&active, &chain, account, seq).is_err());
            assert!(sign(&owner, &chain, account ^ 1, seq).is_err());
            assert!(sign(&owner, &chain, account, seq ^ 1).is_err());
            let mut other = chain;
            other[0] ^= 1;
            assert!(sign(&owner, &other, account, seq).is_err());
        }
    }
}
