//! A single-provider private network: the default token and resource billing
//! of every booted network (the `Genesis` package, which this one brings in),
//! and a producer set capped at 3.
//!
//! There is one token, PSI, and it is transferable: a token that cannot be
//! passed on needs a token policy, which the token service does not have yet.

#[psibase::service(name = "singleprod")]
mod service {
    use psibase::services::producers::Wrapper as Producers;
    use psibase::*;

    const MAX_PRODUCERS: u8 = 3;

    /// Cap the producer set at 3.
    #[action]
    fn set_max_prods() {
        Producers::call_as(Producers::SERVICE).setMaxProds(MAX_PRODUCERS);
    }
}

#[cfg(test)]
mod tests;
