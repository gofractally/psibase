//! TEST TOOL. The node: the test chain, the two test coins on it, and where
//! each transaction is.
use ethbridge_fixtures::{
    abi,
    chain::{Block, Chain, Key, Tx},
};
use revm::primitives::{Address, B256, U256};
use std::collections::HashMap;

/// The chain id of a development chain, unless the caller names another.
pub const CHAIN_ID: u64 = 1337;
/// What solc made of the two test coins (`offchain/contracts`): `bytecode`
/// creates one, `runtime` is what is then at its address.
pub const TEST_COIN: &str = include_str!("../../contracts/TestCoin.json");
pub const TETHER_LIKE: &str = include_str!("../../contracts/TetherLike.json");
/// What the funded account holds at the start: this much ETH, and the whole
/// supply of each coin, which is this many of it.
pub const FUNDED_ETH: u64 = 1_000_000;
pub const COIN_SUPPLY: u64 = 1_000_000_000;
/// The decimals each coin says it has.
pub const TEST_COIN_DECIMALS: u8 = 18;
pub const TETHER_LIKE_DECIMALS: u8 = 6;

/// The bytes of `field` (`bytecode` or `runtime`) of a build record.
pub fn code(record: &str, field: &str) -> Vec<u8> {
    let record: serde_json::Value = serde_json::from_str(record).expect("a build record");
    let code = record[field].as_str().expect("the record has that code");
    hex::decode(code.trim_start_matches("0x")).expect("the code is hex")
}

/// `n` whole coins of a coin with `decimals`, in its smallest unit.
pub fn whole(n: u64, decimals: u8) -> U256 {
    U256::from(n) * U256::from(10).pow(U256::from(decimals))
}

pub struct Node {
    pub chain: Chain,
    /// The one account funded at the start. Its key is its caller's.
    pub funded: Address,
    /// The standard coin: 18 decimals, `transfer` answers `true`.
    pub test_coin: Address,
    /// The coin that behaves as Tether does: 6 decimals, `transfer` answers
    /// nothing.
    pub tether_like: Address,
    /// Where each transaction is: its block's number, and its place there.
    index: HashMap<B256, (u64, usize)>,
}

impl Node {
    /// A chain whose genesis funds `funded`, and on which `funded` has
    /// created the two coins (blocks 1 and 2). `now`: seconds; the three
    /// blocks are dated just before it.
    pub fn new(chain_id: u64, funded: &Key, now: u64) -> Self {
        let genesis = now.max(36) - 36;
        let mut chain = Chain::new(
            chain_id,
            genesis,
            &[(funded.address, whole(FUNDED_ETH, 18))],
        );
        let mut create = |at: u64, record: &str, decimals: u8| {
            let mut creation = code(record, "bytecode");
            creation.extend_from_slice(&abi::tuple(&[abi::uint(whole(COIN_SUPPLY, decimals))]));
            chain.mine(at, vec![Tx::create(funded, creation)]).receipts[0]
                .created
                .expect("the coin was created")
        };
        let test_coin = create(genesis + 12, TEST_COIN, TEST_COIN_DECIMALS);
        let tether_like = create(genesis + 24, TETHER_LIKE, TETHER_LIKE_DECIMALS);
        let mut node = Self {
            chain,
            funded: funded.address,
            test_coin,
            tether_like,
            index: HashMap::new(),
        };
        for number in 0..node.chain.blocks.len() {
            node.index(number);
        }
        node
    }

    fn index(&mut self, number: usize) {
        let block = &self.chain.blocks[number];
        for (place, receipt) in block.receipts.iter().enumerate() {
            self.index
                .insert(receipt.transaction_hash, (block.number, place));
        }
    }

    /// Takes a signed transaction as a node is sent it, and runs it at once
    /// in a block of its own, dated `now` (or a second after the block
    /// before). Answers its hash. `Err`: why it was refused, in words; the
    /// chain is as it was.
    pub fn send(&mut self, raw: &[u8], now: u64) -> Result<B256, String> {
        let at = now.max(self.chain.head().timestamp + 1);
        let block = self.chain.mine_raw(at, raw)?;
        let (number, hash) = (block.number, block.receipts[0].transaction_hash);
        self.index(number as usize);
        Ok(hash)
    }

    /// The block a transaction is in, and its place there.
    pub fn find(&self, hash: B256) -> Option<(&Block, usize)> {
        let (number, place) = *self.index.get(&hash)?;
        Some((&self.chain.blocks[number as usize], place))
    }
}
