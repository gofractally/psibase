#[crate::service(name = "auth-any", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{services::transact::ServiceMethod, AccountNumber, Claim};

    /// Where no gateway asks (`GATEWAY_FLAG` of `flags` is not set):
    /// yes. Where a node's gateway asks: yes for an account with no
    /// host data, and for an account with host data only when
    /// `signedIn` is that account.
    ///
    /// * `signedIn`: the account whose sign-in the request carries,
    ///               where a node's gateway asks; otherwise none
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
    ) -> bool {
        unimplemented!()
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Sets the host data of the sender's account: `data` as it is
    /// given, at most 2,048 bytes. Empty `data` removes what is kept:
    /// the account is open again. The account's sign-ins end.
    #[action]
    fn setHost(data: Vec<u8>) {
        unimplemented!()
    }

    /// The host data of `account`, or none
    #[action]
    fn getHost(account: AccountNumber) -> Option<Vec<u8>> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
