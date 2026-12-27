/// Verifies BLS signatures on BLS12-381, with public keys in G1 (48 bytes)
/// and signatures in G2 (96 bytes): the IETF scheme
/// `BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_`. See the C++ declaration
/// (`packages/system/VerifyBls`) for the encodings.
///
/// `verifyAgg` checks one signature against several keys, which is how a
/// block's finality is proved by one signature (gofractally/psibase#2399).
#[crate::service(name = "verify-bls", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, Checksum256, Claim};

    const SERVICE_FLAGS: u64 = crate::CodeRow::IS_VERIFY;

    /// One signature of one key, of the 32 bytes of `transactionHash`. It
    /// returns `true` or aborts with the refusal's text: the node takes a
    /// transaction's claim only where the code it names returned `true`
    /// (doc/consensus/claims-build.md, 3.2 and 3.3).
    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        unimplemented!()
    }

    /// One signature of several keys: `proof` is the sum of the signatures
    /// that the holders of `keys` each made of the 32 bytes of `hash`. It
    /// returns `true` or aborts with the refusal's text, as `verifySys`
    /// does (doc/consensus/claims-build.md, 3.3 and 5.3).
    #[action]
    fn verifyAgg(hash: Checksum256, keys: Vec<Vec<u8>>, proof: Vec<u8>) -> bool {
        unimplemented!()
    }

    /// A proof of possession, made for one account: the signature by `key`
    /// itself, under the tag of proofs, of the account's number (8 bytes,
    /// least significant first) and then the 48 bytes of `key`.
    ///
    /// It returns `true` or aborts with the refusal's text: a caller takes
    /// `true` and nothing else for a yes (doc/consensus/claims-build.md,
    /// 3.3). NOT SO YET in the C++ build of the service, which returns
    /// nothing until it has moved.
    #[action]
    fn verifyPop(account: AccountNumber, key: Vec<u8>, proof: Vec<u8>) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
