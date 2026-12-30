use crate::{self as psibase, account, AccountNumber};

pub const CREDENTIAL_SENDER: AccountNumber = account!("cred-sys");

#[crate::service(name = "credential", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables, non_snake_case)]
pub mod service {
    use crate::{
        services::transact::ServiceMethod, AccountNumber, Claim, MethodNumber, TimePointSec,
    };

    #[action]
    fn init() {
        unimplemented!()
    }

    #[allow(non_snake_case)]
    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    #[allow(non_snake_case)]
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        unimplemented!()
    }

    #[action]
    #[allow(non_snake_case)]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    #[action]
    #[allow(non_snake_case)]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    #[action]
    #[allow(non_snake_case)]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Issues a credential
    ///
    /// Parameters:
    /// - `pubkey_fingerprint`: The fingerprint of the credential public key
    /// - `verifier`: The account of the verify service that checks proofs made with the key.
    ///   It must be a verify service of this chain.
    /// - `expires`: The number of seconds until the credential expires
    /// - `allowed_actions`: The actions that the credential is allowed to call on the issuer service
    ///
    /// This action is meant to be called inline by another service.
    /// The caller service is the credential issuer.
    ///
    /// A transaction sent from the CREDENTIAL_SENDER account must include a proof for a claim
    /// that matches the specified public key and names the code `verifier` holds when the
    /// transaction runs.
    #[action]
    fn issue(
        pubkey_fingerprint: crate::Checksum256,
        verifier: AccountNumber,
        expires: Option<u32>,
        allowed_actions: Vec<MethodNumber>,
    ) -> u32 {
        unimplemented!()
    }

    /// Gets the fingerprint of the specified credential pubkey
    #[allow(non_snake_case)]
    #[action]
    fn getFingerprint(id: u32) -> crate::Checksum256 {
        unimplemented!()
    }

    /// Gets the `expiry_date` of the specified credential
    #[action]
    fn get_expiry_date(id: u32) -> Option<TimePointSec> {
        unimplemented!()
    }

    /// Gets the `id` of the active credential: the one whose key a claim of
    /// the transaction carries. A claim counts only where it names the code
    /// the credential's verifier holds now, as in `checkAuthSys`.
    #[action]
    fn get_active() -> Option<u32> {
        unimplemented!()
    }

    /// Deletes the specified credential.
    /// Can only be called by the credential's issuer.
    #[action]
    fn consume(id: u32) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
