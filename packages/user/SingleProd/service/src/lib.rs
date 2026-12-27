//! A single-provider private network: the default token and resource billing
//! of every booted network (the `Genesis` package, which this one brings in).
//!
//! It sets no cap on the producers. The most producers a set may name is
//! the producers' own decision (`producers.propose` of `MaxProducers`,
//! gofractally/psibase#2484): a network that wants a cap decides it.
//!
//! There is one token, psi, and it is transferable: a token that cannot be
//! passed on needs a token policy, which the token service does not have yet.

#[psibase::service(name = "singleprod")]
mod service {}

#[cfg(test)]
mod tests;
