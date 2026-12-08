//! Block ids, transaction ids and the block signature preimage
//! (C++ `block.hpp:400-469`, `common/src/block.cpp`).
#![allow(non_snake_case)]

use crate::{
    sha256, Block, BlockHeader, BlockInfo, BlockNum, Checksum256, Merkle, SignedTransaction,
};

/// A transaction in a block has no `subjectiveData` (C++ `check(...,
/// "Missing subjective data")` in the `TransactionInfo` constructor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingSubjectiveData;

impl std::fmt::Display for MissingSubjectiveData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Missing subjective data")
    }
}
impl std::error::Error for MissingSubjectiveData {}

/// The id of a block: the SHA-256 of its header packed without `authCode`,
/// with the first four bytes replaced by the block number, big-endian.
/// Ids therefore sort by height and the number is readable from the id
/// ([`get_block_num`]).
pub fn block_id(header: &BlockHeader) -> Checksum256 {
    let mut id = BlockInfo::make_block_id(header);
    id[..4].copy_from_slice(&header.blockNum.to_be_bytes());
    id
}

/// The block number an id carries (C++ `getBlockNum`, `ForkDb.hpp`).
pub fn get_block_num(id: &Checksum256) -> BlockNum {
    BlockNum::from_be_bytes([id[0], id[1], id[2], id[3]])
}

/// The id of a transaction: the SHA-256 of `SignedTransaction::transaction`
/// as it is carried. Never of a re-encoding.
pub fn transaction_id(trx: &SignedTransaction) -> Checksum256 {
    sha256(trx.transaction.bytes())
}

impl BlockInfo {
    /// C++ `BlockInfo(const BlockHeader&)`. The stored header is the one
    /// given, `authCode` included; the node removes it where it stores the
    /// head (`BlockContext::writeRevision`).
    pub fn new(header: BlockHeader) -> Self {
        let blockId = block_id(&header);
        BlockInfo { header, blockId }
    }

    /// C++ `BlockInfo(const Block&)`.
    pub fn from_block(block: &Block) -> Self {
        Self::new(block.header.clone())
    }

    /// The hash an id is made from, before the block number is written over
    /// its first four bytes (C++ `BlockInfo::makeBlockId`).
    pub fn make_block_id(header: &BlockHeader) -> Checksum256 {
        // authCode can be megabytes of wasm: copy everything but it.
        let without_code = BlockHeader {
            previous: header.previous,
            blockNum: header.blockNum,
            time: header.time,
            producer: header.producer,
            term: header.term,
            commitNum: header.commitNum,
            consensusState: header.consensusState,
            trxMerkleRoot: header.trxMerkleRoot,
            eventMerkleRoot: header.eventMerkleRoot,
            newConsensus: header.newConsensus.clone(),
            authCode: None,
            previousDelta: header.previousDelta,
        };
        sha256(&psio::to_pssz(&without_code))
    }
}

/// A leaf of a block's transaction Merkle tree (C++ `TransactionInfo`).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct TransactionInfo {
    pub transactionId: Checksum256,
    pub signatureHash: Checksum256,
    pub subjectiveDataHash: Checksum256,
}

impl TransactionInfo {
    pub fn new(trx: &SignedTransaction) -> Result<Self, MissingSubjectiveData> {
        let subjective = trx.subjectiveData.as_ref().ok_or(MissingSubjectiveData)?;
        Ok(TransactionInfo {
            transactionId: transaction_id(trx),
            signatureHash: sha256(&psio::to_pssz(&trx.proofs)),
            subjectiveDataHash: sha256(&psio::to_pssz(subjective)),
        })
    }
}

/// The Merkle root of the transactions of a block, which its header holds
/// as `trxMerkleRoot` (C++ `BlockContext.cpp:666-674`).
pub fn trx_merkle_root(
    transactions: &[SignedTransaction],
) -> Result<Checksum256, MissingSubjectiveData> {
    let mut merkle = Merkle::default();
    for trx in transactions {
        merkle.push(&TransactionInfo::new(trx)?);
    }
    Ok(merkle.root())
}

/// What a block producer signs: `00 ce a8 'B'` then the block id (C++
/// `BlockSignatureInfo`). A signed network message begins with its type
/// byte, and type 0 is reserved, so the two never collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSignatureInfo {
    pub data: [u8; 36],
}

impl BlockSignatureInfo {
    pub fn new(blockId: &Checksum256) -> Self {
        let mut data = [0u8; 36];
        data[..4].copy_from_slice(&[0x00, 0xce, 0xa8, b'B']);
        data[4..].copy_from_slice(blockId);
        BlockSignatureInfo { data }
    }
}

impl AsRef<[u8]> for BlockSignatureInfo {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_carries_the_block_number() {
        let header = BlockHeader {
            blockNum: 0x0102_0304,
            ..Default::default()
        };
        let id = block_id(&header);
        assert_eq!(&id[..4], &[1, 2, 3, 4]);
        assert_eq!(get_block_num(&id), 0x0102_0304);
        assert_eq!(&id[4..], &BlockInfo::make_block_id(&header)[4..]);
    }

    #[test]
    fn auth_code_is_not_in_the_id() {
        let mut header = BlockHeader {
            blockNum: 7,
            ..Default::default()
        };
        let id = block_id(&header);
        header.authCode = Some(vec![crate::BlockHeaderCode {
            vmType: 0,
            vmVersion: 1,
            code: vec![1, 2, 3],
        }]);
        assert_eq!(block_id(&header), id);
        header.term = 1;
        assert_ne!(block_id(&header), id);
    }

    #[test]
    fn signature_preimage() {
        let info = BlockSignatureInfo::new(&[0x11; 32]);
        assert_eq!(&info.data[..4], b"\x00\xce\xa8B");
        assert_eq!(&info.data[4..], &[0x11; 32]);
    }

    #[test]
    fn a_transaction_without_subjective_data_has_no_leaf() {
        let trx = SignedTransaction::default();
        assert_eq!(TransactionInfo::new(&trx), Err(MissingSubjectiveData));
        assert_eq!(trx_merkle_root(&[]), Ok([0u8; 32]));
    }
}
