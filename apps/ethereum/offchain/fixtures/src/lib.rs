//! Makes the Ethereum bridge's test evidence, with nothing from outside the
//! tree: the checked-in contracts run in an EVM, in blocks with true roots,
//! and the proofs the bridge's tests read are taken from those blocks.
//!
//! - [`chain`]: a small Ethereum chain in memory. It knows no contract.
//! - [`abi`], [`rlp`], [`trie`]: the encodings a chain and its callers need.
//! - [`evidence`]: a block, a log's receipt proof and an account's proof,
//!   in the form the relay's validator checks. Each is checked by the
//!   validator's own code before it is handed out.
//! - [`vault`]: what the tests need of the ETH vault, and the fixture file.
//!
//! Another contract (a token, another vault) is another module beside
//! [`vault`]: it deploys its checked-in code on a [`chain::Chain`], sends
//! its transactions and takes its evidence the same way.
//!
//! Native only. Nothing here is built for the chain or deployed.
pub mod abi;
pub mod chain;
pub mod evidence;
pub mod trie;
pub mod vault;

/// RLP, by `alloy-rlp`: a byte string, an unsigned integer, and a list of
/// items that are already encoded.
pub mod rlp {
    use alloy_rlp::{Encodable, Header};
    use revm::primitives::U256;

    pub fn bytes(bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        bytes.encode(&mut out);
        out
    }
    pub fn uint(n: impl TryInto<U256>) -> Vec<u8> {
        let mut out = vec![];
        let n: U256 = n.try_into().ok().expect("an unsigned integer");
        n.encode(&mut out);
        out
    }
    pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![];
        Header {
            list: true,
            payload_length: items.iter().map(Vec::len).sum(),
        }
        .encode(&mut out);
        for item in items {
            out.extend_from_slice(item);
        }
        out
    }
}
