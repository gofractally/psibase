//! The `auth-none` service: no transaction of the account is authorized.
//! The Rust form of `../../src/AuthNone.cpp`.

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "auth-none")]
pub mod service {
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        false
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {}

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        Vec::new()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        false
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        true
    }
}
