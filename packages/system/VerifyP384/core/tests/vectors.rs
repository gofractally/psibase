//! `verify_p384_core` against published vectors (tests/data/SOURCES.md) and
//! against signatures made here with a fixed key.
//!
//! The published vectors do not know the low-S rule: a signature they call
//! valid may have s > n/2. Such a signature must be refused as it is, and
//! accepted once s is replaced by n - s. The arithmetic for that is done
//! here on bytes, not with the crate under test.

use serde_json::Value;
use verify_p384_core::{verify, verify_message, Error};

// The order of the curve's group
const N: [u8; 48] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc7, 0x63, 0x4d, 0x81, 0xf4, 0x37, 0x2d, 0xdf,
    0x58, 0x1a, 0x0d, 0xb2, 0x48, 0xb0, 0xa7, 0x7a, 0xec, 0xec, 0x19, 0x6a, 0xcc, 0xc5, 0x29, 0x73,
];

const ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex: {text}");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn spki(point: &[u8]) -> Vec<u8> {
    let mut key = vec![0x30, (ALGORITHM.len() + 3 + point.len()) as u8];
    key.extend_from_slice(&ALGORITHM);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

/// 04 || X || Y as 02/03 || X
fn compressed(uncompressed: &[u8]) -> Vec<u8> {
    assert_eq!(uncompressed.len(), 97);
    let mut point = vec![0x02 | (uncompressed[96] & 1)];
    point.extend_from_slice(&uncompressed[1..49]);
    point
}

/// n - s
fn negated(s: &[u8]) -> [u8; 48] {
    let mut result = [0u8; 48];
    let mut borrow = 0i16;
    for i in (0..48).rev() {
        let mut d = N[i] as i16 - s[i] as i16 - borrow;
        borrow = (d < 0) as i16;
        if d < 0 {
            d += 256;
        }
        result[i] = d as u8;
    }
    assert_eq!(borrow, 0);
    result
}

/// s > n/2, for s in [1, n-1]: s > n - s
fn is_high(s: &[u8]) -> bool {
    s > &negated(s)[..]
}

fn in_range(x: &[u8]) -> bool {
    x.iter().any(|b| *b != 0) && x < &N[..]
}

#[derive(Default, Debug)]
struct Count {
    /// Called valid, low S: accepted
    accepted: usize,
    /// Called valid, high S: refused, and accepted with n - s
    high_s: usize,
    /// Called invalid: refused
    refused: usize,
    /// Called invalid, and not a signature that r || s can hold
    not_representable: usize,
}

/// One published case, against the uncompressed and the compressed form of
/// its key.
fn case(count: &mut Count, name: &str, point: &[u8], message: &[u8], proof: &[u8], valid: bool) {
    assert_eq!(point.len(), 97, "{name}");
    for key in [spki(point), spki(&compressed(point))] {
        let result = verify_message(&key, message, proof);
        if !valid {
            assert!(result.is_err(), "{name}: an invalid signature was accepted");
            continue;
        }
        assert_eq!(proof.len(), 96, "{name}");
        if is_high(&proof[48..]) {
            assert_eq!(
                result,
                Err(Error::InvalidSignature),
                "{name}: high S accepted"
            );
            let mut low = proof.to_vec();
            low[48..].copy_from_slice(&negated(&proof[48..]));
            assert_eq!(verify_message(&key, message, &low), Ok(()), "{name}: n - s");
        } else {
            assert_eq!(result, Ok(()), "{name}: a valid signature was refused");
            // and its other form is the high one
            let mut high = proof.to_vec();
            high[48..].copy_from_slice(&negated(&proof[48..]));
            assert_eq!(
                verify_message(&key, message, &high),
                Err(Error::InvalidSignature),
                "{name}: high S accepted"
            );
        }
    }
    if !valid {
        count.refused += 1;
    } else if is_high(&proof[48..]) {
        count.high_s += 1;
    } else {
        count.accepted += 1;
    }
}

/// The text of a vector file, which is stored compressed (`<file>.gz`)
fn unpacked(file: &str) -> String {
    use std::io::Read;
    let path = format!("{}/tests/data/{file}.gz", env!("CARGO_MANIFEST_DIR"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn wycheproof(file: &str, mut signature: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> Count {
    let root: Value = serde_json::from_str(&unpacked(file)).unwrap();
    let mut count = Count::default();
    let mut total = 0;
    for group in root["testGroups"].as_array().unwrap() {
        assert_eq!(group["sha"], "SHA-384");
        assert_eq!(group["publicKey"]["curve"], "secp384r1");
        let point = hex(group["publicKey"]["uncompressed"].as_str().unwrap());
        // The file's own DER of the key is the claim, byte for byte.
        assert_eq!(hex(group["publicKeyDer"].as_str().unwrap()), spki(&point));
        for test in group["tests"].as_array().unwrap() {
            total += 1;
            let name = format!("{file} tcId {}", test["tcId"]);
            let valid = match test["result"].as_str().unwrap() {
                "valid" => true,
                "invalid" => false,
                // (neither file has an "acceptable" case; one that appears
                // has to be decided here)
                other => panic!("{name}: result {other}"),
            };
            let message = hex(test["msg"].as_str().unwrap());
            match signature(&hex(test["sig"].as_str().unwrap())) {
                Some(proof) => case(&mut count, &name, &point, &message, &proof, valid),
                None => {
                    assert!(!valid, "{name}: valid, and not r || s");
                    count.not_representable += 1;
                }
            }
        }
    }
    assert_eq!(total, root["numberOfTests"].as_u64().unwrap() as usize);
    count
}

/// The signatures of this file are r || s already: every case is given to
/// the verifier as it is, whatever its length.
#[test]
fn wycheproof_p1363() {
    let count = wycheproof("ecdsa_secp384r1_sha384_p1363_test.json", |sig| {
        Some(sig.to_vec())
    });
    println!("{count:?}");
    assert_eq!(count.accepted + count.high_s, 193);
    assert_eq!(count.refused, 87);
    assert!(count.accepted > 50 && count.high_s > 50, "{count:?}");
}

/// One INTEGER of a strict DER signature, as 48 bytes: positive, in the
/// shortest form, at most 48 bytes of value.
fn der_integer(der: &[u8]) -> Option<([u8; 48], &[u8])> {
    let (&[tag, length], rest) = der.split_first_chunk::<2>()?;
    let length = length as usize;
    if tag != 0x02 || length == 0 || length > 49 || rest.len() < length {
        return None;
    }
    let (mut value, rest) = rest.split_at(length);
    if value[0] & 0x80 != 0 {
        return None;
    }
    if value[0] == 0 && value.len() > 1 {
        if value[1] & 0x80 == 0 {
            return None;
        }
        value = &value[1..];
    }
    if value.len() > 48 {
        return None;
    }
    let mut result = [0u8; 48];
    result[48 - value.len()..].copy_from_slice(value);
    Some((result, rest))
}

/// r || s of a signature that is strict DER: SEQUENCE { INTEGER r, INTEGER
/// s } with nothing else in it or after it. Anything else (BER forms,
/// negative or oversized integers, other structures) has no r || s form and
/// cannot reach the verifier at all.
fn der_signature(der: &[u8]) -> Option<Vec<u8>> {
    let (&[tag, length], body) = der.split_first_chunk::<2>()?;
    if tag != 0x30 || length >= 0x80 || length as usize != body.len() {
        return None;
    }
    let (r, rest) = der_integer(body)?;
    let (s, rest) = der_integer(rest)?;
    if !rest.is_empty() {
        return None;
    }
    Some([r, s].concat())
}

/// The signatures of this file are DER. A proof here is r || s, so each is
/// converted when it is strict DER; the many malformed encodings among the
/// invalid cases have no r || s form (they say nothing about this verifier,
/// and are counted apart).
#[test]
fn wycheproof_der() {
    let count = wycheproof("ecdsa_secp384r1_sha384_test.json", der_signature);
    println!("{count:?}");
    assert_eq!(count.accepted + count.high_s, 194);
    assert_eq!(count.refused + count.not_representable, 310);
    assert!(count.refused > 20, "{count:?}");
}

#[test]
fn nist_cavp_sigver() {
    let path = format!(
        "{}/tests/data/nist_cavp_sigver_p384_sha384.rsp",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = Count::default();
    let mut fields = std::collections::HashMap::new();
    for line in text.lines() {
        let Some((name, value)) = line.split_once(" = ") else {
            continue;
        };
        fields.insert(name, value);
        if name != "Result" {
            continue;
        }
        let point = [&[4u8][..], &hex(fields["Qx"]), &hex(fields["Qy"])].concat();
        let proof = [hex(fields["R"]), hex(fields["S"])].concat();
        let name = format!(
            "CAVP case {}",
            count.accepted + count.high_s + count.refused
        );
        let valid = value.starts_with('P');
        assert!(valid || value.starts_with('F'));
        case(
            &mut count,
            &name,
            &point,
            &hex(fields["Msg"]),
            &proof,
            valid,
        );
        fields.clear();
    }
    println!("{count:?}");
    assert_eq!(count.accepted + count.high_s, 3);
    assert_eq!(count.refused, 12);
}

// ---------------------------------------------------------------------
// Signatures made here: a key from fixed bytes, over a 32-byte id.

const ID: [u8; 32] = [0x5a; 32];

struct Signed {
    /// 04 || X || Y
    point: Vec<u8>,
    /// r || s over SHA-384(ID), low S
    proof: Vec<u8>,
}

fn signed() -> Signed {
    use p384::ecdsa::signature::Signer;
    use p384::ecdsa::{Signature, SigningKey};
    let key = SigningKey::from_slice(&[7u8; 48]).unwrap();
    // (ECDSA with SHA-384 over the id as the message; deterministic)
    let signature: Signature = key.sign(&ID);
    let signature = signature.normalize_s().unwrap_or(signature);
    Signed {
        point: key
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec(),
        proof: signature.to_bytes().to_vec(),
    }
}

#[test]
fn a_signature_over_the_id_and_every_single_bit_changed() {
    let Signed { point, proof } = signed();
    let key = spki(&point);
    assert_eq!(key.len(), 120);
    assert_eq!(proof.len(), 96);
    assert!(!is_high(&proof[48..]));
    assert_eq!(verify(&key, &ID, &proof), Ok(()));
    assert_eq!(verify(&spki(&compressed(&point)), &ID, &proof), Ok(()));

    for bit in 0..256 {
        let mut id = ID;
        id[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(verify(&key, &id, &proof), Err(Error::InvalidSignature));
    }
    for bit in 0..proof.len() * 8 {
        let mut changed = proof.clone();
        changed[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            verify(&key, &ID, &changed),
            Err(Error::InvalidSignature),
            "bit {bit} of the proof"
        );
    }
    for form in [key.clone(), spki(&compressed(&point))] {
        for bit in 0..form.len() * 8 {
            let mut changed = form.clone();
            changed[bit / 8] ^= 1 << (bit % 8);
            assert!(
                verify(&changed, &ID, &proof).is_err(),
                "bit {bit} of the key ({} bytes)",
                form.len()
            );
        }
    }
}

#[test]
fn high_s_is_refused() {
    let Signed { point, proof } = signed();
    let key = spki(&point);
    let mut high = proof.clone();
    high[48..].copy_from_slice(&negated(&proof[48..]));
    assert!(is_high(&high[48..]) && in_range(&high[48..]));
    assert_eq!(verify(&key, &ID, &high), Err(Error::InvalidSignature));
    // The largest low s is accepted as a form and the next is not: with r
    // of the signature above neither verifies, so what is told apart here
    // is only that nothing panics at the boundary.
    let mut half = negated(&[0u8; 48]); // n
    let mut carry = 0;
    for byte in half.iter_mut() {
        let next = *byte & 1;
        *byte = (*byte >> 1) | (carry << 7);
        carry = next;
    }
    for s in [half, negated(&half)] {
        let mut edge = proof.clone();
        edge[48..].copy_from_slice(&s);
        assert_eq!(verify(&key, &ID, &edge), Err(Error::InvalidSignature));
    }
}

#[test]
fn r_and_s_out_of_range() {
    let Signed { point, proof } = signed();
    let key = spki(&point);
    for value in [[0u8; 48], N, [0xff; 48]] {
        assert!(!in_range(&value));
        let mut r = proof.clone();
        r[..48].copy_from_slice(&value);
        assert_eq!(verify(&key, &ID, &r), Err(Error::InvalidSignature));
        let mut s = proof.clone();
        s[48..].copy_from_slice(&value);
        assert_eq!(verify(&key, &ID, &s), Err(Error::InvalidSignature));
    }
}

#[test]
fn proofs_and_keys_of_every_wrong_length() {
    let Signed { point, proof } = signed();
    let key = spki(&point);
    let short = spki(&compressed(&point));
    // Every shorter proof, and longer ones
    for length in 0..proof.len() {
        assert_eq!(
            verify(&key, &ID, &proof[..length]),
            Err(Error::InvalidSignature)
        );
    }
    for extra in [1, 2, 96, 1000] {
        let mut long = proof.clone();
        long.resize(proof.len() + extra, 0);
        assert_eq!(verify(&key, &ID, &long), Err(Error::InvalidSignature));
    }
    // Every shorter key (of both forms), and longer ones
    for form in [&key, &short] {
        for length in 0..form.len() {
            assert_eq!(
                verify(&form[..length], &ID, &proof),
                Err(Error::UnsupportedKey),
                "{length} of {} bytes",
                form.len()
            );
        }
        for extra in [1, 2, 48, 1000] {
            let mut long = form.to_vec();
            long.resize(form.len() + extra, 0);
            assert_eq!(verify(&long, &ID, &proof), Err(Error::UnsupportedKey));
        }
    }
    // The point alone, without the SubjectPublicKeyInfo around it
    assert_eq!(verify(&point, &ID, &proof), Err(Error::UnsupportedKey));
    // Another curve's identifier (secp521r1's, 1.3.132.0.35)
    let mut other = key.clone();
    assert_eq!(other[19], 0x22);
    other[19] = 0x23;
    assert_eq!(verify(&other, &ID, &proof), Err(Error::UnsupportedKey));
    // Unused bits in the BIT STRING
    let mut bits = key.clone();
    bits[22] = 1;
    assert_eq!(verify(&bits, &ID, &proof), Err(Error::UnsupportedKey));
}

#[test]
fn points_that_are_not_accepted() {
    let Signed { point, proof } = signed();
    // The hybrid form: 06/07 || X || Y
    let mut hybrid = point.clone();
    hybrid[0] = 0x06 | (point[96] & 1);
    assert_eq!(verify(&spki(&hybrid), &ID, &proof), Err(Error::InvalidKey));
    // Other prefixes
    for prefix in [0x00, 0x01, 0x02, 0x03, 0x05, 0xff] {
        let mut other = point.clone();
        other[0] = prefix;
        assert_eq!(verify(&spki(&other), &ID, &proof), Err(Error::InvalidKey));
    }
    let mut other = compressed(&point);
    other[0] = 0x04;
    assert_eq!(verify(&spki(&other), &ID, &proof), Err(Error::InvalidKey));
    // The other point with the same X: a key, not this one
    let mut mirror = compressed(&point);
    mirror[0] ^= 1;
    assert_eq!(
        verify(&spki(&mirror), &ID, &proof),
        Err(Error::InvalidSignature)
    );
    // Not on the curve
    let mut off = point.clone();
    off[96] ^= 1;
    assert_eq!(verify(&spki(&off), &ID, &proof), Err(Error::InvalidKey));
    // A coordinate that is not below the field prime
    let mut above = point.clone();
    above[1..49].copy_from_slice(&[0xff; 48]);
    assert_eq!(verify(&spki(&above), &ID, &proof), Err(Error::InvalidKey));
    let mut above = compressed(&point);
    above[1..].copy_from_slice(&[0xff; 48]);
    assert_eq!(verify(&spki(&above), &ID, &proof), Err(Error::InvalidKey));
}

/// The service signs nothing but ids, and what is signed is the id as the
/// message: a signature over the id taken for the digest, or over another
/// hash of it, is not one.
#[test]
fn the_digest_is_sha384_of_the_id() {
    use p384::ecdsa::signature::hazmat::PrehashSigner;
    use p384::ecdsa::{Signature, SigningKey};
    use sha2::{Digest, Sha256, Sha384, Sha512};
    let signing = SigningKey::from_slice(&[7u8; 48]).unwrap();
    let key = spki(signing.verifying_key().to_encoded_point(false).as_bytes());
    let over = |digest: &[u8]| {
        let signature: Signature = signing.sign_prehash(digest).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    };
    assert_eq!(verify(&key, &ID, &over(&Sha384::digest(ID))), Ok(()));
    let mut padded = [0u8; 48];
    padded[16..].copy_from_slice(&ID);
    for digest in [
        &padded[..],
        &Sha256::digest(ID)[..],
        &Sha512::digest(ID)[..48],
        &Sha384::digest(Sha384::digest(ID))[..],
    ] {
        assert_eq!(
            verify(&key, &ID, &over(digest)),
            Err(Error::InvalidSignature)
        );
    }
}
