/// The owners above an account, nearest first: each is the owner of the
/// one before, and all but the last are themselves under this service.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[allow(non_snake_case)]
pub struct OwnerChain {
    /// At most `MAX_OWNER_STEPS` (5).
    pub owners: Vec<crate::AccountNumber>,
    /// The auth service of the last of `owners`, which answers for the
    /// account; none: there is no such owner.
    pub authService: Option<crate::AccountNumber>,
    /// The last of `owners` is itself owned: the chain is longer than
    /// is followed, and nobody answers for the account.
    pub more: bool,
}

#[crate::service(name = "auth-delg", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::OwnerChain;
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
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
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
    /// * `true`: If the sender's owner is among the authorizers
    /// * `false`: Otherwise
    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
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

    /// The chain of owners of `account`: the owners above it, nearest
    /// first, and the auth service of the last of them, which answers for
    /// `account`. A read.
    #[action]
    fn ownerChain(account: AccountNumber) -> OwnerChain {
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
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
