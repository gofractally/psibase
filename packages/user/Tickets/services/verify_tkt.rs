//! Stateless admission evidence. The proof carries a P-256 key and
//! signature. The transaction commits to the key hash and signed digest.
//! Only Tickets decides what that digest must represent.
#![allow(non_snake_case)]

use psibase::{Checksum256, Claim, KeyType};
use tickets_core::VERIFY_TKT;

// DER SubjectPublicKeyInfo: id-ecPublicKey, prime256v1, BIT STRING with
// zero unused bits containing exactly 33 compressed point bytes.
const COMPRESSED_R1: [u8; 26] = [
    0x30, 0x39, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x22, 0,
];

fn split(claim: &Claim, proof: &[u8]) -> Option<(Checksum256, Claim)> {
    if claim.service != VERIFY_TKT
        || claim.rawData.len() != 64
        || proof.len() != 97
        || !matches!(proof[0], 2 | 3)
        || psibase::sha256(&proof[..33]) != claim.rawData[..32]
    {
        return None;
    }
    Some((
        claim.rawData[32..].try_into().ok()?,
        Claim {
            service: KeyType::Secp256r1.verifier(),
            rawData: [&COMPRESSED_R1[..], &proof[..33]].concat(),
        },
    ))
}

#[psibase::service(name = "verify-tkt")]
pub mod service {
    use psibase::services::verify_r1;
    use psibase::*;

    /// Check the holder's application signature. The usher separately
    /// authorizes the enclosing transaction under their own account.
    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) {
        let _ = transactionHash;
        let Some((digest, key)) = crate::split(&claim, &proof) else {
            abort_message("invalid ticket evidence")
        };
        // verify-r1 checks that the point is on the curve and enforces low-S.
        verify_r1::Wrapper::call().verifySys(digest, key, proof[33..].to_vec());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_canonical_evidence_reaches_verify_r1() {
        let mut proof = vec![2; 97];
        let mut claim = Claim {
            service: VERIFY_TKT,
            rawData: [psibase::sha256(&proof[..33]), [4; 32]].concat(),
        };
        let (digest, key) = split(&claim, &proof).unwrap();
        assert_eq!(digest, [4; 32]);
        assert_eq!(
            psibase::ec_point(&key.rawData, KeyType::Secp256r1),
            Some(&proof[..33])
        );
        assert_eq!(psibase::verifier_for(&key.rawData), Some(key.service));
        for length in [0, 1, 33, 64, 96] {
            assert!(split(&claim, &proof[..length]).is_none());
        }
        proof.push(0);
        assert!(split(&claim, &proof).is_none());
        proof.pop();
        proof[1] ^= 1;
        assert!(split(&claim, &proof).is_none());
        proof[0] = 4;
        claim.rawData[..32].copy_from_slice(&psibase::sha256(&proof[..33]));
        assert!(split(&claim, &proof).is_none());
        proof[0] = 3;
        claim.rawData[..32].copy_from_slice(&psibase::sha256(&proof[..33]));
        assert!(split(&claim, &proof).is_some());
        claim.service = key.service;
        assert!(split(&claim, &proof).is_none());
        claim.service = VERIFY_TKT;
        claim.rawData.pop();
        assert!(split(&claim, &proof).is_none());
    }
}
