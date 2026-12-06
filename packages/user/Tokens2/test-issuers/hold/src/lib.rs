//! TEST TRUSTEE: a service that holds funds of a token for others (an
//! escrow service in small). It has no rules of its own here: the tests
//! act as its account. What it is for is its QUERY SERVICE, `r-t2-hold`
//! at the sub-account `t2-hold+1`, which shows that a trustee's own query
//! service is answered by tokens2 as the trustee
//! (gofractally/psibase#2410).
#![allow(non_snake_case)]

#[psibase::service(name = "t2-hold")]
pub mod service {
    /// Nothing: the service exists to have an account and a query service.
    #[action]
    fn noop() {}
}
