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
//! EVIDENCE MODE (`eth-devnode serve --evidence`, [`node::Node::of_evidence`])
//! is the same TEST TOOL on another chain: THE BRIDGE'S TEST EVIDENCE'S OWN,
//! as the generator runs it (`ethbridge_fixtures::vault::run`, chain 1337,
//! the run the fixture file's proofs are taken from). On it are the bridge's
//! vault, the two test coins registered with the vault (the same checked-in
//! code, at the evidence's addresses), the three deposits and the three
//! executed batches, one payment of which the vault could not deliver and
//! keeps. A wallet that reads this node can so be asked what the vault
//! keeps for an address, and its coins are the very contracts the bridge's
//! tests hold. The funded account is the evidence's deployer: its key is
//! the generator's own TEST key, made by the generator's library, never
//! written or said here, and it holds what the run left it. A block made
//! here (a transaction sent to the node) comes after the evidence's last:
//! no proof of the evidence file is of such a block, and the node proves
//! nothing itself.
//!
//! - [`node`]: the chain, the two coins, and where each transaction is.
//! - [`rpc`]: the JSON-RPC methods, single and in a batch.
//! - [`http`]: the server, and the small client the two commands use.
//! - [`give`]: the two commands: give an address ETH, give it coins.
//! - [`beacon`]: with `serve --beacon`, A TEST BEACON CHAIN around the
//!   node's blocks, answered on a light client's two routes: a known test
//!   key signs as the whole sync committee. It proves nothing of any
//!   network (see its first page).
//!
//! What it does not do, so that nobody reads more into a test than is
//! there: there is no pool (a transaction is in a block of its own at once,
//! or refused), no state but the latest, no filter but `eth_getLogs`, no
//! access list, no transaction type but 2, no account but the one funded at
//! the start, and no consensus: nothing here is final in any sense (the
//! test beacon chain calls a block final half a minute after its date, by
//! its own clock and a key anybody has).
pub mod beacon;
pub mod give;
pub mod http;
pub mod node;
pub mod rpc;
