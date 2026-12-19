//! What the plugin asks the app's query service (`btc+1`,
//! ../../query/src/graphql.rs) in a read: the texts, and nothing else.
//!
//! In a file of their own because the service's tests ask a real query
//! service these very texts on a simulated chain (../../service/src/tests.rs
//! names this file): the plugin's own tests play the node, and a field
//! renamed in the query service alone would otherwise fail nowhere.

/// The bridge: anybody's to read.
pub const BRIDGE_QUERY: &str = "query { bridge { ready network token paused reason required relayHeight relayTime relayPaused minDeposit minWithdrawal serviceFee depositFeeBps nextFeeBps nextFeeAt } }";

/// What is asked of an account's own (`mine(owner: "<account>")`),
/// answered to that account only.
pub const MINE_FIELDS: &str = "{ held addresses { index address } withdrawals { id address amount maxFee serviceFee status batch signed } }";
