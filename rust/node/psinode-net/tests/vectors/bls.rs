//! BLS12-381 for the shared vectors: fixed test keys, signing, and a
//! verifier with the rules of the `verify-bls` service
//! (`packages/system/VerifyBls`), on the Rust interface of blst, the library
//! the service links.
//!
//! Used by the generators (`psinode-difftest/tests/bls_vectors.rs`,
//! `psinode-difftest/tests/peer_vectors.rs`) and by the reader
//! (`../golden.rs`).
use blst::min_pk::{AggregatePublicKey, AggregateSignature, PublicKey, SecretKey, Signature};
use blst::BLST_ERROR;

/// C++ `VerifyBls::signatureTag`
pub const SIGNATURE_TAG: &[u8] = b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
/// C++ `VerifyBls::possessionTag`
pub const POSSESSION_TAG: &[u8] = b"BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";

pub const KEY_SIZE: usize = 48;
pub const SIGNATURE_SIZE: usize = 96;

/// The test key of a name: the IETF KeyGen of fixed bytes.
pub fn secret(name: &str) -> SecretKey {
    let ikm = format!("psibase finality test key: {:<32}", name);
    SecretKey::key_gen(ikm.as_bytes(), &[]).unwrap()
}

pub fn public(sk: &SecretKey) -> [u8; KEY_SIZE] {
    sk.sk_to_pk().compress()
}

/// The signature of 32 bytes (a hash) by one key
pub fn sign(sk: &SecretKey, hash: &[u8]) -> [u8; SIGNATURE_SIZE] {
    sk.sign(hash, SIGNATURE_TAG, &[]).compress()
}

/// The bytes a proof of possession signs (C++
/// `VerifyBls::possessionMessage`): the account's number, 8 bytes, least
/// significant first, then the 48 bytes of the key.
pub fn possession_message(account: psibase::AccountNumber, key: &[u8]) -> Vec<u8> {
    let mut message = account.value.to_le_bytes().to_vec();
    message.extend_from_slice(key);
    message
}

/// A key's proof of possession for one account: its signature of
/// `possession_message`, under the tag of proofs.
pub fn possession(sk: &SecretKey, account: psibase::AccountNumber) -> [u8; SIGNATURE_SIZE] {
    sk.sign(
        &possession_message(account, &public(sk)),
        POSSESSION_TAG,
        &[],
    )
    .compress()
}

/// The IETF scheme's own PopProve: over the key alone, for no account. Not
/// what `verify-bls` takes; here for the case that says so.
pub fn possession_of_no_account(sk: &SecretKey) -> [u8; SIGNATURE_SIZE] {
    sk.sign(&public(sk), POSSESSION_TAG, &[]).compress()
}

/// The sum of signatures
pub fn aggregate(signatures: &[[u8; SIGNATURE_SIZE]]) -> [u8; SIGNATURE_SIZE] {
    let parsed: Vec<Signature> = signatures
        .iter()
        .map(|s| Signature::uncompress(s).unwrap())
        .collect();
    let refs: Vec<&Signature> = parsed.iter().collect();
    AggregateSignature::aggregate(&refs, true)
        .unwrap()
        .to_signature()
        .compress()
}

fn key(bytes: &[u8]) -> Option<PublicKey> {
    if bytes.len() != KEY_SIZE {
        return None;
    }
    let pk = PublicKey::uncompress(bytes).ok()?;
    // Not the point at infinity, and in the subgroup
    pk.validate().ok()?;
    Some(pk)
}

fn signature(bytes: &[u8]) -> Option<Signature> {
    if bytes.len() != SIGNATURE_SIZE {
        return None;
    }
    let sig = Signature::uncompress(bytes).ok()?;
    // Not the point at infinity, and in the subgroup
    sig.validate(true).ok()?;
    Some(sig)
}

/// `VerifyBls::verifySys`
pub fn verify(key_: &[u8], hash: &[u8], proof: &[u8]) -> bool {
    let (Some(pk), Some(sig)) = (key(key_), signature(proof)) else {
        return false;
    };
    sig.verify(false, hash, SIGNATURE_TAG, &[], &pk, false) == BLST_ERROR::BLST_SUCCESS
}

/// `VerifyBls::verifyAgg`
pub fn verify_aggregate(keys: &[Vec<u8>], hash: &[u8], proof: &[u8]) -> bool {
    if keys.is_empty() {
        return false;
    }
    let Some(pks) = keys
        .iter()
        .map(|k| key(k))
        .collect::<Option<Vec<PublicKey>>>()
    else {
        return false;
    };
    let refs: Vec<&PublicKey> = pks.iter().collect();
    let Ok(sum) = AggregatePublicKey::aggregate(&refs, false) else {
        return false;
    };
    let sum = sum.to_public_key();
    if sum.validate().is_err() {
        return false;
    }
    let Some(sig) = signature(proof) else {
        return false;
    };
    sig.verify(false, hash, SIGNATURE_TAG, &[], &sum, false) == BLST_ERROR::BLST_SUCCESS
}

/// `VerifyBls::verifyPop`
pub fn verify_possession(account: psibase::AccountNumber, key_: &[u8], proof: &[u8]) -> bool {
    let (Some(pk), Some(sig)) = (key(key_), signature(proof)) else {
        return false;
    };
    sig.verify(
        false,
        &possession_message(account, key_),
        POSSESSION_TAG,
        &[],
        &pk,
        false,
    ) == BLST_ERROR::BLST_SUCCESS
}

/// The bitmap of an aggregated proof (C++ `AggregateConfirm::signers`):
/// producer i of `signed` (the producers in ascending order of their names)
/// is bit (i % 8) of byte (i / 8).
pub fn bitmap(signed: &[bool]) -> Vec<u8> {
    let mut result = vec![0u8; signed.len().div_ceil(8)];
    for (i, s) in signed.iter().enumerate() {
        if *s {
            result[i / 8] |= 1 << (i % 8);
        }
    }
    result
}

/// The producers a bitmap names, for `count` producers; nothing if it is
/// not the one encoding of a set (its length, or a bit past the last
/// producer).
pub fn signers(bitmap: &[u8], count: usize) -> Option<Vec<bool>> {
    if bitmap.len() != count.div_ceil(8) {
        return None;
    }
    let result: Vec<bool> = (0..count)
        .map(|i| bitmap[i / 8] & (1 << (i % 8)) != 0)
        .collect();
    (self::bitmap(&result) == bitmap).then_some(result)
}

// ---- Points that only a generator of vectors needs

/// The other square root: the key or signature of the negated secret.
pub fn negated<const N: usize>(mut point: [u8; N]) -> [u8; N] {
    point[0] ^= 0x20;
    point
}

/// `a - b` for two keys
pub fn key_difference(a: &[u8; KEY_SIZE], b: &[u8; KEY_SIZE]) -> [u8; KEY_SIZE] {
    let a = PublicKey::uncompress(a).unwrap();
    let b = PublicKey::uncompress(&negated(*b)).unwrap();
    AggregatePublicKey::aggregate(&[&a, &b], false)
        .unwrap()
        .to_public_key()
        .compress()
}

/// A point on the curve of G1 that is not in the subgroup, compressed
pub fn outside_g1() -> [u8; KEY_SIZE] {
    for x in 1u8..=255 {
        let mut bytes = [0u8; KEY_SIZE];
        bytes[0] = 0x80;
        bytes[KEY_SIZE - 1] = x;
        if let Ok(pk) = PublicKey::uncompress(&bytes) {
            if pk.validate().is_err() {
                return bytes;
            }
        }
    }
    panic!("no point outside G1 found");
}

/// A point on the curve of G2 that is not in the subgroup, compressed
pub fn outside_g2() -> [u8; SIGNATURE_SIZE] {
    for x in 1u8..=255 {
        let mut bytes = [0u8; SIGNATURE_SIZE];
        bytes[0] = 0x80;
        bytes[SIGNATURE_SIZE - 1] = x;
        if let Ok(sig) = Signature::uncompress(&bytes) {
            if sig.validate(true).is_err() {
                return bytes;
            }
        }
    }
    panic!("no point outside G2 found");
}
