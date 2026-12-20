//! Evidence taken from a [`Chain`], in the form the relay's validator
//! checks (`ethrelay_core`). Nothing leaves here unchecked: each proof is
//! run through the validator's own code and must give the fact that was
//! read from the EVM.
use crate::chain::{Block, Chain};
use ethrelay_core::{
    execution_header, AccountFact, AccountProof, ExecutionFact, Fact, ReceiptFact, ReceiptProof,
    Witness,
};
use revm::primitives::{Address, B256};
use serde::Serialize;

/// What the relay keeps of an Ethereum block, and the header that hashes
/// to it.
#[derive(Serialize)]
pub struct BlockFacts {
    pub hash: String,
    pub parent_hash: String,
    pub state_root: String,
    pub receipts_root: String,
    pub number: u64,
    /// The header's RLP: its keccak-256 is `hash`.
    pub header: String,
}

/// A log, proven to be in a block.
#[derive(Serialize)]
pub struct Proved {
    pub block: BlockFacts,
    pub witness: Witness,
    pub fact: Fact,
}

pub fn block(block: &Block) -> BlockFacts {
    let facts = BlockFacts {
        hash: hex::encode(block.hash),
        parent_hash: hex::encode(block.parent_hash),
        state_root: hex::encode(block.state_root),
        receipts_root: hex::encode(block.receipts_root),
        number: block.number,
        header: hex::encode(&block.header),
    };
    assert_eq!(
        execution_header(&facts.header).expect("a header the validator reads"),
        ExecutionFact {
            block_hash: facts.hash.clone(),
            parent_hash: facts.parent_hash.clone(),
            state_root: facts.state_root.clone(),
            receipts_root: facts.receipts_root.clone(),
            block_number: facts.number,
        }
    );
    facts
}

/// The first log that `emitter` wrote with `topic` in transaction
/// `transaction` of block `number`, with the proof of its receipt.
pub fn log(
    chain: &Chain,
    number: u64,
    transaction: usize,
    emitter: Address,
    topic: B256,
) -> Proved {
    let sealed = &chain.blocks[number as usize];
    let receipt = &sealed.receipts[transaction];
    assert!(receipt.success, "the transaction failed");
    let index = receipt
        .log(emitter, topic)
        .expect("the log is in the receipt");
    let log = &receipt.logs[index];
    let proof = ReceiptProof {
        receipts_root: hex::encode(sealed.receipts_root),
        transaction_index: transaction as u64,
        log_index: index as u32,
        nodes: chain
            .receipt_proof(number, transaction)
            .iter()
            .map(hex::encode)
            .collect(),
    };
    // As read from the EVM, not from the proof.
    let fact = ReceiptFact {
        receipts_root: proof.receipts_root.clone(),
        transaction_index: proof.transaction_index,
        log_index: proof.log_index,
        address: hex::encode(log.address),
        topics: log.topics().iter().map(hex::encode).collect(),
        data: hex::encode(&log.data.data),
    };
    assert_eq!(proof.check().expect("a proof the validator accepts"), fact);
    Proved {
        block: block(sealed),
        witness: Witness::Receipt(proof),
        fact: Fact::Receipt(fact),
    }
}

/// The proof of the account at `address` in the state after block `number`.
pub fn account(chain: &Chain, number: u64, address: Address) -> (Witness, AccountFact) {
    let proof = AccountProof {
        state_root: hex::encode(chain.blocks[number as usize].state_root),
        address: hex::encode(address),
        nodes: chain
            .account_proof(number, address)
            .iter()
            .map(hex::encode)
            .collect(),
    };
    let fact = proof.check().expect("a proof the validator accepts");
    (Witness::Account(proof), fact)
}
