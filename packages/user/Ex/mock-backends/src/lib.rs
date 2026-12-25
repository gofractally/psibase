//! MOCK BACKENDS of the exchange, for tests on the host: the service `ex`
//! with its query service and index ([`ex::MockEx`], driven by the model
//! `ex-model`), and the token service's calls of `tokens-contract.md`
//! ([`tokens::MockTokens`]).
//!
//! WHAT THE MOCKS DO NOT REPRODUCE of the real ones is written in
//! `README` terms in `../client-plugin/CONTRACT-NOTES.md` (section
//! "The mocks"). In short: no authorization or signatures, no forks, no
//! resource limits; `public.quote`, `entry`, `audit`, `marketsOf`,
//! `sidePoolsOf` are not answered; GraphQL without variables or fragments.

pub mod ex;
pub mod gql;
pub mod tokens;

pub use ex::MockEx;
pub use tokens::MockTokens;
