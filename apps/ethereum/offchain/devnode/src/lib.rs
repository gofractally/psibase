//! TEST TOOL. A development Ethereum node, in memory, for the tests and the
//! walk of the Ethereum app's wallet. It is not a node of any network, it
//! keeps nothing when it stops, anybody who can reach its port can do
//! anything on it, and the one funded key is a test key its caller made.
//! NEVER USE IT WITH ANYTHING OF VALUE.
//!
//! What it is: the in-memory chain of the evidence generator
//! (`offchain/fixtures`, used as a library: the EVM is revm, blocks have
//! true roots, a transaction is the signed EIP-1559 bytes a real node is
//! sent), with two test coins deployed on it, behind Ethereum's JSON-RPC
//! over plain HTTP on `127.0.0.1`.
//!
//! - [`node`]: the chain, the two coins, and where each transaction is.
//! - [`rpc`]: the JSON-RPC methods, single and in a batch.
//! - [`http`]: the server, and the small client the two commands use.
//! - [`give`]: the two commands: give an address ETH, give it coins.
//!
//! What it does not do, so that nobody reads more into a test than is
//! there: there is no pool (a transaction is in a block of its own at once,
//! or refused), no state but the latest, no filter but `eth_getLogs`, no
//! access list, no transaction type but 2, no account but the one funded at
//! the start, and no consensus: nothing here is final in any sense.
pub mod give;
pub mod http;
pub mod node;
pub mod rpc;
