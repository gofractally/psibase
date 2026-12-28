#[crate::service(name = "auth-delg", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{
        services::accounts::NewAccountMode, services::transact::ServiceMethod, AccountNumber,
        Action, Claim,
    };

    /// This is an implementation of the standard auth service interface defined in [SystemService::AuthInterface]
    ///
    /// This action is automatically called by `transact` when an account using this auth service submits a
    /// transaction.
    ///
    /// This action forwards verification to the owning account
    ///
    /// What a node's gateway adds to the question is passed on unchanged:
    /// `flags` whole, and `signedIn`, the account whose sign-in the
    /// request carries. So an account whose owner is left to its host
    /// (`auth-any` with host data) is sent as, at a gateway, only under
    /// the owner's sign-in. The owned account's own sign-in is not the
    /// owner's: it buys nothing here.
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

    /// Returns the owner of `owner`, if any. (The parameter is called `owner`
    /// because that is the name the C++ service reflects; its C++ declaration
    /// says `account`.)
    #[action]
    fn getOwner(owner: AccountNumber) -> Option<AccountNumber> {
        unimplemented!()
    }

    /// Returns the owner of `owner` (named as the C++ service reflects it)
    ///
    /// Aborts if the account has no owner.
    #[action]
    fn checkOwner(owner: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// This is an implementation of the standard auth service interface defined in [SystemService::AuthInterface]
    ///
    /// This action is automatically called by `accounts` when an account is configured to use this auth service.
    ///
    /// Verifies that a particular user is allowed to use a particular auth service.
    ///
    /// This action allows any user who has already set an owning account with `AuthDelegate::setOwner`.
    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    /// Get the accounts this auth service delegates authority to for a sender.
    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    /// Check whether a specified set of authorizer accounts are sufficient to authorize sending a
    /// transaction from a specified sender.
    ///
    /// * `sender`: The sender account for the transaction potentially being authorized.
    /// * `authorizers`: The set of accounts that have already authorized the execution of the transaction.
    ///
    /// Returns:
    /// * `true`: If the sender's owner is among the authorizers; or the
    ///   sender itself is, and its owner's auth service says that the owner
    ///   alone is enough for `method`
    /// * `false`: Otherwise
    #[action]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        unimplemented!()
    }

    /// Check whether a specified set of rejecter accounts are sufficient to reject (cancel) a
    /// transaction from a specified sender.
    ///
    /// * `sender`: The sender account for the transaction potentially being rejected.
    /// * `rejecters`: The set of accounts that have already authorized the rejection of the
    ///               transaction.
    ///
    /// Returns:
    /// * `true`: If the sender's owner is among the rejecters
    /// * `false`: Otherwise
    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Set the owner of the sender account
    ///
    /// Whenever a sender using this auth service submits a transaction, authorization
    /// for the owned account will check authorization for the owner instead.
    #[action]
    fn setOwner(owner: AccountNumber) {
        unimplemented!()
    }

    /// Create a new account with the specified name, owned by the specified `owner` account.
    ///
    /// The behavior if the account already exists is determined by `mode`
    ///
    /// Returns true if an account was created
    #[action]
    fn newAccount(name: AccountNumber, owner: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    /// The owner of `account` (the sender) sends `actions` as `account`, in order.
    ///
    /// Each action must name `account` as its sender. Before each one the
    /// owner's auth service is asked what `checkAuthSys` asks it for a
    /// transaction sent as `account`, with the claims of the transaction
    /// this runs in. If an action aborts, so does this.
    #[action]
    fn actAs(account: AccountNumber, actions: Vec<Action>) {
        unimplemented!()
    }

    /// What `person` may do as `role`: 3 (approve) when `person` owns `role`
    /// and `role`'s auth service is this one now; otherwise 0.
    #[action]
    fn mayAct(role: AccountNumber, person: AccountNumber) -> u8 {
        unimplemented!()
    }

    /// The accounts whose row names `owner`, in order of name from `from`
    /// on, at most `most` of them and at most 64.
    #[action]
    fn ownedBy(owner: AccountNumber, from: AccountNumber, most: u16) -> Vec<AccountNumber> {
        unimplemented!()
    }

    /// Create a hash-backed primary account with its full spelling.
    #[action]
    fn newNamed(name: String, owner: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
