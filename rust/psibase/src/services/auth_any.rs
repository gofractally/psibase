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
    /// the account is open again. `data` is public: `getHost` answers
    /// anybody, and it lies in every node's state and in a block.
    ///
    /// The account's number in `accounts` (`authSequence`), the number
    /// a sign-in's token is held to, moves on EVERY call that is not
    /// refused, also one that changes nothing. A sign-in made before is
    /// then no longer the account, and no new one is made at a node's
    /// door: `/login` and a push over HTTP ask with `GATEWAY_FLAG` and
    /// nobody signed in, which is refused for an account with host data.
    #[action]
    fn setHost(data: Vec<u8>) {
        unimplemented!()
    }

    /// Makes the account `name` on this service with `data` as its host
    /// data, in one action: the account is left to its host from the
    /// start and is open at no time. `data` as for `setHost`, and not
    /// empty: an account with no host data is an open account, which
    /// `accounts` makes. Refused if the name is an account already.
    ///
    /// Anybody may send it, as anybody may make an account: the rules of
    /// `accounts` for a new name hold (its length, its first characters).
    #[action]
    fn newAccount(name: AccountNumber, data: Vec<u8>) {
        unimplemented!()
    }

    /// `newAccount` for a name that is kept by its spelling (a name too
    /// long to be its own number)
    #[action]
    fn newNamed(name: String, data: Vec<u8>) {
        unimplemented!()
    }

    /// The host data of `account`, or none. Answers anybody: host data
    /// never holds a secret, and a value kept there must stand guessing
    /// by anybody.
    #[action]
    fn getHost(account: AccountNumber) -> Option<Vec<u8>> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
