//! A small Ethereum chain for tests, in memory: signed transactions run in
//! an EVM (revm), in blocks whose header commits to what really happened.
//!
//! Every block's header is a Shanghai header (17 fields; the fork the
//! contracts here are compiled for). Its hash is the keccak-256 of its RLP.
//! Its `state_root`, `transactions_root` and `receipts_root` are the roots
//! of the tries of the accounts after the block, of its signed transactions
//! and of their receipts. Gas, the base fee (EIP-1559) and the logs' bloom
//! are the EVM's own. Nothing is random: the same calls make the same bytes.
//!
//! What it is not: there is no consensus (nobody attests to these blocks;
//! the relay's TEST beacon chain is wrapped around them), no withdrawals and
//! no network.
//!
//! A transaction somebody else signed is taken too ([`Chain::mine_raw`]:
//! the bytes a node is sent, read by [`decode`]), and a call is run without
//! being kept ([`Chain::simulate`]): what the development node
//! (`offchain/devnode`) serves. Neither is used in making the test evidence.
use crate::{rlp, trie};
use k256::ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey};
use revm::{
    context::{BlockEnv, TxEnv},
    context_interface::result::{ExecutionResult, Output},
    database::{AccountState, CacheDB, EmptyDB},
    primitives::{
        alloy_primitives::logs_bloom, hardfork::SpecId, keccak256, Address, Bytes, Log, TxKind,
        B256, KECCAK_EMPTY, U256,
    },
    state::AccountInfo,
    Context, ExecuteCommitEvm, ExecuteEvm, MainBuilder, MainContext,
};

pub const GWEI: u64 = 1_000_000_000;
/// A block's gas limit.
pub const BLOCK_GAS: u64 = 30_000_000;
/// The base fee of the first block (EIP-1559).
pub const FIRST_BASE_FEE: u64 = GWEI;
/// What every transaction offers: at most 2 gwei a gas, 1 gwei of it a tip.
pub const MAX_FEE: u64 = 2 * GWEI;
pub const TIP: u64 = GWEI;
/// Who is paid the tips: the zero address, as on a development chain.
pub const FEE_RECIPIENT: Address = Address::ZERO;
/// keccak-256 of the RLP of an empty list: a block without uncles.
const NO_UNCLES: [u8; 32] = [
    0x1d, 0xcc, 0x4d, 0xe8, 0xde, 0xc7, 0x5d, 0x7a, 0xab, 0x85, 0xb5, 0x67, 0xb6, 0xcc, 0xd4, 0x1a,
    0xd3, 0x12, 0x45, 0x1b, 0x94, 0x8a, 0x74, 0x13, 0xf0, 0xa1, 0x42, 0xfd, 0x40, 0xd4, 0x93, 0x47,
];

/// An account that signs transactions. A TEST key: it is written in the
/// source and holds nothing anywhere.
pub struct Key {
    secret: SigningKey,
    pub address: Address,
}
impl Key {
    /// `secret`: 32 bytes, in hex.
    pub fn new(secret: &str) -> Self {
        let secret = SigningKey::from_slice(&hex::decode(secret).unwrap()).unwrap();
        let point = secret.verifying_key().to_encoded_point(false);
        let address = Address::from_slice(&keccak256(&point.as_bytes()[1..])[12..]);
        Self { secret, address }
    }
}

/// A transaction to sign and run. The chain fills in the nonce and the fees.
pub struct Tx<'a> {
    pub from: &'a Key,
    /// None: the transaction creates a contract, and `data` is its code.
    pub to: Option<Address>,
    pub value: U256,
    pub data: Vec<u8>,
    pub gas: u64,
}
impl<'a> Tx<'a> {
    pub fn create(from: &'a Key, code: Vec<u8>) -> Self {
        Self {
            from,
            to: None,
            value: U256::ZERO,
            data: code,
            gas: 5_000_000,
        }
    }
    pub fn call(from: &'a Key, to: Address, data: Vec<u8>) -> Self {
        Self {
            from,
            to: Some(to),
            value: U256::ZERO,
            data,
            gas: 1_000_000,
        }
    }
    pub fn value(mut self, wei: U256) -> Self {
        self.value = wei;
        self
    }
}

#[derive(Clone, Debug)]
pub struct Receipt {
    pub transaction_hash: B256,
    pub success: bool,
    pub gas_used: u64,
    /// Of this transaction and those before it in the block.
    pub cumulative_gas_used: u64,
    /// None when the transaction failed.
    pub logs: Vec<Log>,
    /// The contract a creation made.
    pub created: Option<Address>,
    /// What the call returned, or the data of its revert.
    pub output: Vec<u8>,
}
impl Receipt {
    /// As the receipts trie holds it: the type (2, EIP-1559) and the RLP of
    /// status, cumulative gas, bloom and logs.
    pub fn encoded(&self) -> Vec<u8> {
        let logs: Vec<Vec<u8>> = self
            .logs
            .iter()
            .map(|log| {
                let topics: Vec<Vec<u8>> = log
                    .topics()
                    .iter()
                    .map(|t| rlp::bytes(t.as_slice()))
                    .collect();
                rlp::list(&[
                    rlp::bytes(log.address.as_slice()),
                    rlp::list(&topics),
                    rlp::bytes(&log.data.data),
                ])
            })
            .collect();
        let mut out = vec![2];
        out.extend_from_slice(&rlp::list(&[
            rlp::uint(self.success as u64),
            rlp::uint(self.cumulative_gas_used),
            rlp::bytes(logs_bloom(&self.logs).as_slice()),
            rlp::list(&logs),
        ]));
        out
    }
    /// The position of the first log `emitter` wrote with `topic` first.
    pub fn log(&self, emitter: Address, topic: B256) -> Option<usize> {
        self.logs
            .iter()
            .position(|log| log.address == emitter && log.topics().first() == Some(&topic))
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub number: u64,
    pub timestamp: u64,
    pub hash: B256,
    pub parent_hash: B256,
    pub state_root: B256,
    pub transactions_root: B256,
    pub receipts_root: B256,
    pub gas_used: u64,
    pub base_fee: u64,
    /// The header's RLP. `hash` is its keccak-256.
    pub header: Vec<u8>,
    /// The signed transactions, as the block's body holds them.
    pub transactions: Vec<Vec<u8>>,
    pub receipts: Vec<Receipt>,
    /// The leaves of the state trie after this block: keccak-256 of an
    /// address, and that account's RLP.
    state: Vec<(Vec<u8>, Vec<u8>)>,
}

pub struct Chain {
    pub chain_id: u64,
    /// Block 0 is the genesis.
    pub blocks: Vec<Block>,
    db: CacheDB<EmptyDB>,
}

impl Chain {
    /// A chain whose genesis, at `timestamp`, gives each of `funded` its
    /// balance (in wei).
    pub fn new(chain_id: u64, timestamp: u64, funded: &[(Address, U256)]) -> Self {
        let mut db = CacheDB::new(EmptyDB::default());
        for (address, balance) in funded {
            db.insert_account_info(
                *address,
                AccountInfo {
                    balance: *balance,
                    ..Default::default()
                },
            );
        }
        let mut chain = Self {
            chain_id,
            blocks: vec![],
            db,
        };
        chain.seal(0, timestamp, B256::ZERO, FIRST_BASE_FEE, vec![], vec![]);
        chain
    }

    pub fn head(&self) -> &Block {
        self.blocks.last().unwrap()
    }

    /// Runs `transactions`, in order, in a new block at `timestamp`. A
    /// transaction that reverts is in the block, with a failed receipt. One
    /// that is not valid (a fee it cannot pay, more gas than is left in the
    /// block) is a mistake in the test, and panics.
    pub fn mine(&mut self, timestamp: u64, transactions: Vec<Tx>) -> &Block {
        let parent = self.head();
        assert!(
            timestamp > parent.timestamp,
            "a block is later than its parent"
        );
        let (number, parent_hash) = (parent.number + 1, parent.hash);
        let base_fee = next_base_fee(parent.gas_used, parent.base_fee);
        let block = self.env(number, timestamp, base_fee);
        let (mut signed, mut receipts, mut gas) = (vec![], Vec::<Receipt>::new(), 0);
        for tx in transactions {
            let nonce = self.nonce(tx.from.address);
            let raw = sign(self.chain_id, nonce, &tx);
            let chain_id = self.chain_id;
            assert!(gas + tx.gas <= BLOCK_GAS, "the block is full");
            let result = self
                .transact(
                    &block,
                    TxEnv::builder()
                        .tx_type(Some(2))
                        .caller(tx.from.address)
                        .kind(tx.to.map_or(TxKind::Create, TxKind::Call))
                        .value(tx.value)
                        .data(Bytes::from(tx.data))
                        .nonce(nonce)
                        .chain_id(Some(chain_id))
                        .gas_limit(tx.gas)
                        .max_fee_per_gas(MAX_FEE.into())
                        .gas_priority_fee(Some(TIP.into()))
                        .build()
                        .unwrap(),
                )
                .expect("a valid transaction");
            gas += result.tx_gas_used();
            receipts.push(receipt(keccak256(&raw), &result, gas));
            signed.push(raw);
        }
        self.seal(number, timestamp, parent_hash, base_fee, signed, receipts);
        self.head()
    }

    /// Runs one transaction in the EVM and keeps what it changed. `Err`: it
    /// is not valid (a nonce that is not the sender's next, a fee it cannot
    /// pay or that is under the block's, more gas than a block has), in the
    /// EVM's words; nothing was changed.
    fn transact(&mut self, block: &BlockEnv, tx: TxEnv) -> Result<ExecutionResult, String> {
        let chain_id = self.chain_id;
        let mut evm = Context::mainnet()
            .with_db(&mut self.db)
            .modify_cfg_chained(|cfg| {
                cfg.chain_id = chain_id;
                cfg.set_spec_and_mainnet_gas_params(SpecId::SHANGHAI);
            })
            .with_block(block.clone())
            .build_mainnet();
        evm.transact_commit(tx).map_err(|e| e.to_string())
    }

    /// Runs ONE TRANSACTION SOMEBODY ELSE SIGNED (`raw`: the bytes a node is
    /// sent, an EIP-1559 transaction) in a new block at `timestamp`, with
    /// the fees it offers. `Err`: it cannot be read ([`decode`]) or is not
    /// valid, in words; no block was made. A transaction that reverts is in
    /// the block, with a failed receipt.
    pub fn mine_raw(&mut self, timestamp: u64, raw: &[u8]) -> Result<&Block, String> {
        let tx = decode(raw)?;
        let parent = self.head();
        if timestamp <= parent.timestamp {
            return Err("a block is later than its parent".to_string());
        }
        if tx.chain_id != self.chain_id {
            return Err(format!(
                "the transaction is for chain {}, and this is chain {}",
                tx.chain_id, self.chain_id
            ));
        }
        if tx.gas > BLOCK_GAS {
            return Err("the transaction asks for more gas than a block has".to_string());
        }
        // The EVM here counts a fee in 128 bits; no real fee is near that.
        let fee = |fee: U256| u128::try_from(fee).map_err(|_| "the fee offered is beyond counting");
        let (tip, max_fee) = (fee(tx.tip)?, fee(tx.max_fee)?);
        let (number, parent_hash) = (parent.number + 1, parent.hash);
        let base_fee = next_base_fee(parent.gas_used, parent.base_fee);
        let block = self.env(number, timestamp, base_fee);
        let result = self.transact(
            &block,
            TxEnv::builder()
                .tx_type(Some(2))
                .caller(tx.from)
                .kind(tx.to.map_or(TxKind::Create, TxKind::Call))
                .value(tx.value)
                .data(Bytes::from(tx.data.clone()))
                .nonce(tx.nonce)
                .chain_id(Some(tx.chain_id))
                .gas_limit(tx.gas)
                .max_fee_per_gas(max_fee)
                .gas_priority_fee(Some(tip))
                .build()
                .map_err(|e| format!("{e:?}"))?,
        )?;
        let receipts = vec![receipt(tx.hash, &result, result.tx_gas_used())];
        self.seal(
            number,
            timestamp,
            parent_hash,
            base_fee,
            vec![raw.to_vec()],
            receipts,
        );
        Ok(self.head())
    }

    /// What a transaction of `from` (to `to`, or creating a contract) would
    /// do now: run on a copy, with all of a block's gas and no fee asked.
    /// Nothing is kept. `Err`: it cannot be run at all (more is sent than
    /// `from` has), in the EVM's words.
    pub fn simulate(
        &self,
        from: Address,
        to: Option<Address>,
        value: U256,
        data: Vec<u8>,
    ) -> Result<ExecutionResult, String> {
        self.simulate_with(from, to, value, data, BLOCK_GAS)
    }

    /// [`Chain::simulate`], with `gas` as the transaction's limit: what it
    /// would do if it brought that much and no more.
    pub fn simulate_with(
        &self,
        from: Address,
        to: Option<Address>,
        value: U256,
        data: Vec<u8>,
        gas: u64,
    ) -> Result<ExecutionResult, String> {
        let head = self.head();
        let (mut db, chain_id) = (self.db.clone(), self.chain_id);
        let mut evm = Context::mainnet()
            .with_db(&mut db)
            .modify_cfg_chained(|cfg| {
                cfg.chain_id = chain_id;
                cfg.set_spec_and_mainnet_gas_params(SpecId::SHANGHAI);
            })
            .with_block(self.env(head.number + 1, head.timestamp + 12, 0))
            .build_mainnet();
        Ok(evm
            .transact(
                TxEnv::builder()
                    .tx_type(Some(2))
                    .caller(from)
                    .kind(to.map_or(TxKind::Create, TxKind::Call))
                    .value(value)
                    .data(Bytes::from(data))
                    .nonce(self.nonce(from))
                    .chain_id(Some(chain_id))
                    .gas_limit(gas)
                    .max_fee_per_gas(0)
                    .gas_priority_fee(Some(0))
                    .build()
                    .map_err(|e| format!("{e:?}"))?,
            )
            .map_err(|e| e.to_string())?
            .result)
    }

    /// What a call of `to` by `from` returns now, or the data of its revert.
    /// Nothing is kept, and no fee is asked.
    pub fn call(
        &self,
        from: Address,
        to: Address,
        value: U256,
        data: Vec<u8>,
    ) -> Result<Vec<u8>, Vec<u8>> {
        match self
            .simulate(from, Some(to), value, data)
            .expect("a call that can run")
        {
            ExecutionResult::Success { output, .. } => Ok(output.into_data().to_vec()),
            ExecutionResult::Revert { output, .. } => Err(output.to_vec()),
            ExecutionResult::Halt { .. } => Err(vec![]),
        }
    }

    pub fn nonce(&self, address: Address) -> u64 {
        self.db
            .cache
            .accounts
            .get(&address)
            .map_or(0, |a| a.info.nonce)
    }
    pub fn balance(&self, address: Address) -> U256 {
        self.db
            .cache
            .accounts
            .get(&address)
            .map_or(U256::ZERO, |a| a.info.balance)
    }
    /// The code at `address` (none: empty).
    pub fn code(&self, address: Address) -> Vec<u8> {
        self.db
            .cache
            .accounts
            .get(&address)
            .and_then(|a| self.db.cache.contracts.get(&a.info.code_hash))
            .map_or(vec![], |code| code.original_bytes().to_vec())
    }

    /// The nodes of block `block`'s receipts trie that prove the receipt of
    /// its transaction `index`, from the root down.
    pub fn receipt_proof(&self, block: u64, index: usize) -> Vec<Vec<u8>> {
        let block = &self.blocks[block as usize];
        assert!(index < block.receipts.len(), "no such transaction");
        let receipts: Vec<Vec<u8>> = block.receipts.iter().map(Receipt::encoded).collect();
        let (root, nodes) = trie::build(trie::list(&receipts), Some(&trie::list_key(index)));
        assert_eq!(root, block.receipts_root);
        nodes
    }

    /// The nodes of the state trie after block `block` that prove the
    /// account at `address`, from the root down.
    pub fn account_proof(&self, block: u64, address: Address) -> Vec<Vec<u8>> {
        let block = &self.blocks[block as usize];
        let key = keccak256(address);
        assert!(
            block.state.iter().any(|(k, _)| k == key.as_slice()),
            "no such account in that block's state"
        );
        let (root, nodes) = trie::build(block.state.clone(), Some(key.as_slice()));
        assert_eq!(root, block.state_root);
        nodes
    }

    fn env(&self, number: u64, timestamp: u64, base_fee: u64) -> BlockEnv {
        BlockEnv {
            number: U256::from(number),
            beneficiary: FEE_RECIPIENT,
            timestamp: U256::from(timestamp),
            gas_limit: BLOCK_GAS,
            basefee: base_fee,
            difficulty: U256::ZERO,
            prevrandao: Some(B256::ZERO),
            ..Default::default()
        }
    }

    /// The accounts as the state trie holds them now. An account with no
    /// nonce, no balance and no code is not in the state (EIP-161).
    fn state(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut leaves = vec![];
        for (address, account) in &self.db.cache.accounts {
            let info = &account.info;
            let code_hash = if info.code_hash == B256::ZERO {
                KECCAK_EMPTY
            } else {
                info.code_hash
            };
            if account.account_state == AccountState::NotExisting
                || (info.nonce == 0 && info.balance.is_zero() && code_hash == KECCAK_EMPTY)
            {
                continue;
            }
            // A storage trie: keccak-256 of a slot's number, and the RLP of
            // what it holds. A slot that holds zero is not in it.
            let storage = account
                .storage
                .iter()
                .filter(|(_, value)| !value.is_zero())
                .map(|(slot, value)| {
                    (
                        keccak256(slot.to_be_bytes::<32>()).to_vec(),
                        rlp::uint(*value),
                    )
                })
                .collect();
            leaves.push((
                keccak256(address).to_vec(),
                rlp::list(&[
                    rlp::uint(info.nonce),
                    rlp::uint(info.balance),
                    rlp::bytes(trie::root(storage).as_slice()),
                    rlp::bytes(code_hash.as_slice()),
                ]),
            ));
        }
        leaves.sort();
        leaves
    }

    fn seal(
        &mut self,
        number: u64,
        timestamp: u64,
        parent_hash: B256,
        base_fee: u64,
        transactions: Vec<Vec<u8>>,
        receipts: Vec<Receipt>,
    ) {
        let state = self.state();
        let state_root = trie::root(state.clone());
        let transactions_root = trie::root(trie::list(&transactions));
        let encoded: Vec<Vec<u8>> = receipts.iter().map(Receipt::encoded).collect();
        let receipts_root = trie::root(trie::list(&encoded));
        let gas_used = receipts.last().map_or(0, |r| r.cumulative_gas_used);
        let bloom = logs_bloom(receipts.iter().flat_map(|r| &r.logs));
        let header = rlp::list(&[
            rlp::bytes(parent_hash.as_slice()),
            rlp::bytes(&NO_UNCLES),
            rlp::bytes(FEE_RECIPIENT.as_slice()),
            rlp::bytes(state_root.as_slice()),
            rlp::bytes(transactions_root.as_slice()),
            rlp::bytes(receipts_root.as_slice()),
            rlp::bytes(bloom.as_slice()),
            rlp::uint(0u64), // difficulty: none since the merge
            rlp::uint(number),
            rlp::uint(BLOCK_GAS),
            rlp::uint(gas_used),
            rlp::uint(timestamp),
            rlp::bytes(&[]),      // extra data
            rlp::bytes(&[0; 32]), // prevrandao: what the EVM was given
            rlp::bytes(&[0; 8]),  // nonce: none since the merge
            rlp::uint(base_fee),
            rlp::bytes(trie::root(vec![]).as_slice()), // no withdrawals
        ]);
        let hash = keccak256(&header);
        // What BLOCKHASH answers in later blocks.
        self.db.cache.block_hashes.insert(U256::from(number), hash);
        self.blocks.push(Block {
            number,
            timestamp,
            hash,
            parent_hash,
            state_root,
            transactions_root,
            receipts_root,
            gas_used,
            base_fee,
            header,
            transactions,
            receipts,
            state,
        });
    }
}

/// EIP-1559: a block's base fee, from its parent's gas and base fee.
pub fn next_base_fee(parent_gas_used: u64, parent_base_fee: u64) -> u64 {
    let (used, base, target) = (
        u128::from(parent_gas_used),
        u128::from(parent_base_fee),
        u128::from(BLOCK_GAS / 2),
    );
    let next = if used > target {
        base + (base * (used - target) / target / 8).max(1)
    } else {
        base - base * (target - used) / target / 8
    };
    next as u64
}

/// A signed EIP-1559 transaction, read: who signed it, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    /// Who signed it: recovered from its signature.
    pub from: Address,
    pub chain_id: u64,
    pub nonce: u64,
    /// The most it pays a gas beyond the block's base fee, in wei.
    pub tip: U256,
    /// The most it pays a gas in all, in wei.
    pub max_fee: U256,
    pub gas: u64,
    /// None: it creates a contract.
    pub to: Option<Address>,
    pub value: U256,
    pub data: Vec<u8>,
    /// Its signature: the parity of the point's y (0 or 1), r and s.
    pub parity: u8,
    pub r: U256,
    pub s: U256,
    /// Its hash: the keccak-256 of its bytes.
    pub hash: B256,
}

/// Reads a signed EIP-1559 transaction as a node is sent it: the type `02`
/// and the RLP of its twelve fields. `Err`: why it is not one, in words (a
/// type other than 2, a number written with a leading zero, an access list
/// that is not empty, a signature with a high `s` or of no key).
pub fn decode(raw: &[u8]) -> Result<Signed, String> {
    use alloy_rlp::Header;
    /// The next field, a byte string.
    fn item<'a>(fields: &mut &'a [u8], what: &str) -> Result<&'a [u8], String> {
        Header::decode_bytes(fields, false).map_err(|e| format!("{what}: {e}"))
    }
    fn number(bytes: &[u8], what: &str) -> Result<U256, String> {
        if bytes.first() == Some(&0) || bytes.len() > 32 {
            return Err(format!("{what} is not a number as RLP writes one"));
        }
        Ok(U256::from_be_slice(bytes))
    }
    fn small<T: TryFrom<U256>>(bytes: &[u8], what: &str) -> Result<T, String> {
        T::try_from(number(bytes, what)?).map_err(|_| format!("{what} is too large"))
    }
    let Some((&2, mut body)) = raw.split_first() else {
        return Err("not an EIP-1559 transaction (its first byte is not 02)".to_string());
    };
    let bad = |e: alloy_rlp::Error| format!("the transaction's encoding: {e}");
    let whole = Header::decode_bytes(&mut body, true).map_err(bad)?;
    if !body.is_empty() {
        return Err("bytes follow the transaction".to_string());
    }
    let mut fields = whole;
    let chain_id: u64 = small(item(&mut fields, "the chain id")?, "the chain id")?;
    let nonce: u64 = small(item(&mut fields, "the nonce")?, "the nonce")?;
    let tip = number(item(&mut fields, "the tip")?, "the tip")?;
    let max_fee = number(item(&mut fields, "the fee")?, "the fee")?;
    let gas: u64 = small(item(&mut fields, "the gas")?, "the gas")?;
    let to = match item(&mut fields, "the recipient")? {
        [] => None,
        to if to.len() == 20 => Some(Address::from_slice(to)),
        _ => return Err("the recipient is not an address".to_string()),
    };
    let value = number(item(&mut fields, "the value")?, "the value")?;
    let data = item(&mut fields, "the data")?.to_vec();
    let access = Header::decode_bytes(&mut fields, true).map_err(bad)?;
    if !access.is_empty() {
        return Err("a transaction with an access list is not taken here".to_string());
    }
    // What was signed: the type and the list of the nine fields so far.
    let unsigned = &whole[..whole.len() - fields.len()];
    let parity: u8 = small(item(&mut fields, "the parity")?, "the signature's parity")?;
    let r = number(item(&mut fields, "the signature")?, "the signature")?;
    let s = number(item(&mut fields, "the signature")?, "the signature")?;
    if !fields.is_empty() {
        return Err("the transaction has more than twelve fields".to_string());
    }
    let mut signed = vec![2];
    Header {
        list: true,
        payload_length: unsigned.len(),
    }
    .encode(&mut signed);
    signed.extend_from_slice(unsigned);
    let signature = Signature::from_scalars(r.to_be_bytes::<32>(), s.to_be_bytes::<32>())
        .map_err(|_| "the signature is not one".to_string())?;
    if signature.normalize_s().is_some() {
        return Err("the signature's s is in the upper half (EIP-2)".to_string());
    }
    let id = RecoveryId::from_byte(parity)
        .filter(|_| parity < 2)
        .ok_or("the signature's parity is 0 or 1")?;
    let key = VerifyingKey::recover_from_prehash(keccak256(&signed).as_slice(), &signature, id)
        .map_err(|_| "the signature is of no key".to_string())?;
    let point = key.to_encoded_point(false);
    Ok(Signed {
        from: Address::from_slice(&keccak256(&point.as_bytes()[1..])[12..]),
        chain_id,
        nonce,
        tip,
        max_fee,
        gas,
        to,
        value,
        data,
        parity,
        r,
        s,
        hash: keccak256(raw),
    })
}

/// The signed EIP-1559 transaction, as a block's body holds it.
pub fn sign(chain_id: u64, nonce: u64, tx: &Tx) -> Vec<u8> {
    let mut fields = vec![
        rlp::uint(chain_id),
        rlp::uint(nonce),
        rlp::uint(TIP),
        rlp::uint(MAX_FEE),
        rlp::uint(tx.gas),
        rlp::bytes(tx.to.as_ref().map_or(&[][..], |a| a.as_slice())),
        rlp::uint(tx.value),
        rlp::bytes(&tx.data),
        rlp::list(&[]), // no access list
    ];
    let mut unsigned = vec![2];
    unsigned.extend_from_slice(&rlp::list(&fields));
    let hash = keccak256(&unsigned);
    let (signature, parity) = tx
        .from
        .secret
        .sign_prehash_recoverable(hash.as_slice())
        .unwrap();
    assert!(signature.normalize_s().is_none(), "a low-s signature");
    let (r, s) = signature.split_bytes();
    fields.push(rlp::uint(u64::from(parity.to_byte())));
    fields.push(rlp::uint(U256::from_be_slice(&r)));
    fields.push(rlp::uint(U256::from_be_slice(&s)));
    let mut signed = vec![2];
    signed.extend_from_slice(&rlp::list(&fields));
    signed
}

fn receipt(transaction_hash: B256, result: &ExecutionResult, cumulative_gas_used: u64) -> Receipt {
    let (logs, created, output) = match result {
        ExecutionResult::Success { logs, output, .. } => (
            logs.clone(),
            match output {
                Output::Create(_, address) => *address,
                Output::Call(_) => None,
            },
            output.data().to_vec(),
        ),
        ExecutionResult::Revert { output, .. } => (vec![], None, output.to_vec()),
        ExecutionResult::Halt { .. } => (vec![], None, vec![]),
    };
    Receipt {
        transaction_hash,
        success: result.is_success(),
        gas_used: result.tx_gas_used(),
        cumulative_gas_used,
        logs,
        created,
        output,
    }
}
