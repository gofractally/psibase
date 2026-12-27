//! The `verify-bls` service: verifies BLS signatures over BLS12-381, of one
//! key or of several keys' sum. The Rust form of `../../src/VerifyBls.cpp`
//! on the same library, blst; the scheme and the encodings are written in
//! `../../include/services/system/VerifyBls.hpp`.
//!
//! What blst's decoding already refuses: a length other than the
//! compressed one, the uncompressed form, a coordinate that is not below
//! the field's prime, flag bits that do not fit the point, a point that is
//! not on the curve. So a point has one encoding. What is refused here in
//! addition: the point at infinity, and a point outside the subgroup of
//! prime order.

//!
//! blst's C functions are called as the C++ service calls them, not
//! through the crate's `min_pk` types: those reach the crate's thread pool
//! (and through it an import no service has).

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "verify-bls")]
pub mod service {
    use blst::*;
    use psibase::*;

    /// The domain separation tag of a signature
    const SIGNATURE_TAG: &[u8] = b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
    /// The domain separation tag of a proof of possession
    const POSSESSION_TAG: &[u8] = b"BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
    const KEY_SIZE: usize = 48;
    const SIGNATURE_SIZE: usize = 96;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn key(encoded: &[u8]) -> blst_p1_affine {
        let mut result = blst_p1_affine::default();
        check(encoded.len() == KEY_SIZE, "invalid public key");
        unsafe {
            check(
                blst_p1_uncompress(&mut result, encoded.as_ptr()) == BLST_ERROR::BLST_SUCCESS,
                "invalid public key",
            );
            check(!blst_p1_affine_is_inf(&result), "invalid public key");
            check(blst_p1_affine_in_g1(&result), "invalid public key");
        }
        result
    }

    fn signature(encoded: &[u8]) -> blst_p2_affine {
        let mut result = blst_p2_affine::default();
        check(encoded.len() == SIGNATURE_SIZE, "signature invalid");
        unsafe {
            check(
                blst_p2_uncompress(&mut result, encoded.as_ptr()) == BLST_ERROR::BLST_SUCCESS,
                "signature invalid",
            );
            check(!blst_p2_affine_is_inf(&result), "signature invalid");
            check(blst_p2_affine_in_g2(&result), "signature invalid");
        }
        result
    }

    // e(key, H(message)) == e(G1, signature), with H under `tag`
    fn verify(key: &blst_p1_affine, signature: &blst_p2_affine, message: &[u8], tag: &[u8]) {
        let result = unsafe {
            blst_core_verify_pk_in_g1(
                key,
                signature,
                true,
                message.as_ptr(),
                message.len(),
                tag.as_ptr(),
                tag.len(),
                core::ptr::null(),
                0,
            )
        };
        check(result == BLST_ERROR::BLST_SUCCESS, "signature invalid");
    }

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        let k = key(&claim.rawData);
        let sig = signature(&proof);
        verify(&k, &sig, &transactionHash[..], SIGNATURE_TAG);
        // The node takes a claim only where its code returned `true`; a
        // refusal is an abort, in `verify` (doc/consensus/claims-build.md,
        // 3.3).
        true
    }

    /// One signature of `hash` by the sum of `keys`
    ///
    /// It returns `true` or aborts with the refusal's text, as `verifySys`
    /// does: whoever asks takes `true` and nothing else for a yes
    /// (doc/consensus/claims-build.md, 3.3 and 5.3).
    #[action]
    fn verifyAgg(hash: Checksum256, keys: Vec<Vec<u8>>, proof: Vec<u8>) -> bool {
        check(!keys.is_empty(), "no public keys");
        let mut sum = blst_p1::default();
        let mut first = true;
        for encoded in &keys {
            let k = key(encoded);
            unsafe {
                if first {
                    blst_p1_from_affine(&mut sum, &k);
                } else {
                    let so_far = sum;
                    blst_p1_add_or_double_affine(&mut sum, &so_far, &k);
                }
            }
            first = false;
        }
        let mut all = blst_p1_affine::default();
        unsafe {
            blst_p1_to_affine(&mut all, &sum);
            // Keys that add up to nothing: no signature is one of theirs.
            check(!blst_p1_affine_is_inf(&all), "invalid public key");
        }
        let sig = signature(&proof);
        verify(&all, &sig, &hash[..], SIGNATURE_TAG);
        true
    }

    /// A proof that the holder of `key` signed for `account` with it: a
    /// signature under the possession tag of the account's number, low
    /// byte first, and the key.
    ///
    /// It returns `true` or aborts with the refusal's text, as `verifySys`
    /// does: a caller takes `true` and nothing else for a yes
    /// (doc/consensus/claims-build.md, 3.3).
    #[action]
    fn verifyPop(account: AccountNumber, key: Vec<u8>, proof: Vec<u8>) -> bool {
        let k = self::key(&key);
        let sig = signature(&proof);
        let mut message = account.value.to_le_bytes().to_vec();
        message.extend_from_slice(&key);
        verify(&k, &sig, &message, POSSESSION_TAG);
        true
    }
}
