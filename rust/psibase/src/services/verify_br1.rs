/// Verifies signatures made with secp256r1 (P-256) keys, with BearSSL: the
/// second verifier for the curve, which an account may choose in auth-sig.
/// See `psibase::allowed_verifiers`.
#[crate::service(name = "verify-br1", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{Checksum256, Claim};

    const SERVICE_FLAGS: u64 = crate::CodeRow::IS_VERIFY;

    /// Whether `proof` is the claim's key's signature of the 32 bytes of
    /// `transactionHash`. Declared as every checker's action is: it returns
    /// `true` or aborts with the refusal's text
    /// (doc/consensus/claims-build.md, 3.2 and 3.3). NOT SO YET: this
    /// service has a C++ build only, and that build returns nothing until
    /// it has moved. A caller that reads the answer aborts there, and the
    /// node refuses a transaction's claim that names its code.
    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
