//! The proof that a transaction is in a block (gofractally/psibase#3278):
//! the record and the check of it. The Rust twin of
//! `SystemService::InclusionProof` and `checkInclusionProof`
//! (packages/system/Transact/include/services/system/InclusionProof.hpp).
//! A node hands the record to the sender of a transaction in the reply to
//! a push ([`crate::PushReply`]; packages/system/Transact/PUSH-LEVELS.md,
//! "The proof").
//!
//! WHAT IT PROVES: that the block with THIS ID holds the transaction, at
//! this place, and what the transaction was billed (its subjective data).
//! WHAT IT DOES NOT: that the block is the chain's. That stays the word of
//! the node, or of whatever shows the block's id to be final.
//!
//! WHO IT IS FOR: the sender of the transaction, about the sender's own
//! transaction, and nobody else. The tree's inner nodes are 16 bytes
//! ([`crate::TREE_NODE_LENGTH`]). A block's own producer could, with about
//! 2^64 hashes within its own unbroken turn of blocks, make one block id
//! stand over two sets of transactions, and the only one fooled would be
//! the sender. Nothing that pays or releases anything to a third party may
//! rely on this proof: proofs for another party or another chain are the
//! merkle service's events, whose hashes are 32 bytes.
//!
//! THE RECORD'S PACKING IS EXACT. The record will never gain a member, and
//! it is declared so: its packing has no leading length and no room for
//! one. Whoever is handed the packed bytes checks them with the form that
//! takes the bytes ([`packed_inclusion_proof_block`],
//! [`check_packed_inclusion_proof`]), which refuses whatever is not
//! exactly the record's packing; a record that was unpacked by other means
//! has lost what that check looks at.
//!
//! The cases every reader is held to, with every value of every step, and
//! the records that must be refused:
//! doc/consensus/vectors/inclusion-proof.json
//! (`rust/psibase/tests/inclusion_proof.rs` reads it).
#![allow(non_snake_case)]

use crate::{
    fold_transaction_tree_path, split_transaction_tree_path, subjective_data_hash,
    transaction_leaf, trx_hash_of, BlockInfo, Checksum256,
};

/// The proof that one transaction is in one block.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct InclusionProof {
    /// The place of the transaction's leaf in the block's tree, from 0.
    pub place: u32,
    /// The number of leaves of the block's tree.
    pub leaves: u32,
    /// The transaction's subjective data, the items as the block holds
    /// them: what it was billed.
    pub subjective: Vec<Vec<u8>>,
    /// The other sides from the leaf up, one after the other: 32 bytes
    /// where the other side is a lone leaf, 16 where it is a node
    /// ([`split_transaction_tree_path`]).
    pub siblings: Vec<u8>,
    /// The hash of the block's signatures section.
    pub proofHash: Checksum256,
    /// The block's header, the bytes exactly as they are hashed to the
    /// block's id: a packed [`crate::BlockHeader`] with `authCode` absent
    /// and every other member as the block has it
    /// ([`crate::header_without_auth_code`]). A reader unpacks it as a
    /// header for `previous`, the block's number and `trxHash`; optional
    /// members move what lies after them, so nothing in it is read by a
    /// fixed place.
    pub header: Vec<u8>,
}

/// The id of the block that `proof` shows the transaction `id` to be in,
/// or `None` if it shows no such thing: the header is not a header, there
/// is no such place, the path has not the bytes its place asks for, or
/// what it folds to is not under the header's `trxHash`.
///
/// The whole check: the header is exactly the packing of a header, and
/// has no `authCode` (even an empty list of code is another byte string
/// than the one a block's id is the hash of);
/// `leaf = transaction_leaf(id, SHA-256(list(subjective)))`; the leaf is
/// folded with `place`, `leaves`, `siblings` and the header's `previous`;
/// `SHA-256(root ‖ proofHash)` is the header's `trxHash`; the block's id
/// is the SHA-256 of the header's bytes as they are given, with the
/// block's number, high byte first, over its first four bytes.
///
/// It says which block a proof is OF. Only the comparison with an id the
/// caller already has makes it a proof of anything
/// ([`check_inclusion_proof`]).
pub fn inclusion_proof_block(id: &Checksum256, proof: &InclusionProof) -> Option<Checksum256> {
    // Exactly a packed header; its id is of the bytes as they are given
    // and its members are read from them, never packed again.
    let block = BlockInfo::from_packed(&proof.header).ok()?;
    // And the one that is hashed: one with the code of auth services is
    // not, though the id it is given above is the block's.
    if block.header.authCode.is_some() {
        return None;
    }
    let path = split_transaction_tree_path(proof.place, proof.leaves, &proof.siblings)?;
    let leaf = transaction_leaf(id, &subjective_data_hash(&proof.subjective));
    let root = fold_transaction_tree_path(
        &leaf,
        proof.place,
        proof.leaves,
        &path,
        &block.header.previous,
    )?;
    (trx_hash_of(Some(&root), &proof.proofHash) == block.header.trxHash).then_some(block.blockId)
}

/// Whether `proof` shows the transaction `id` to be in the block
/// `block_id`. THE CALLER NAMES THE BLOCK IT EXPECTS: a proof says which
/// block it is of, and a record with one bit of its header changed is a
/// proof of another block (one that does not exist), not a refused proof.
pub fn check_inclusion_proof(
    id: &Checksum256,
    proof: &InclusionProof,
    block_id: &Checksum256,
) -> bool {
    inclusion_proof_block(id, proof).as_ref() == Some(block_id)
}

/// [`inclusion_proof_block`] of the record's PACKED bytes, as they are
/// received and kept. Bytes that are not exactly the packing of a record
/// are refused ([`crate::exact_pssz`]): offsets that are out of order or
/// leave bytes between the parts, a list packed another way than the one
/// way, the older form with a leading length. (A byte added after the
/// record is one more byte of `header`, its last member, which is then
/// not exactly a packed header.)
pub fn packed_inclusion_proof_block(id: &Checksum256, packed: &[u8]) -> Option<Checksum256> {
    let proof: InclusionProof = crate::exact_pssz(packed).ok()?;
    inclusion_proof_block(id, &proof)
}

/// [`check_inclusion_proof`] of the record's packed bytes
/// ([`packed_inclusion_proof_block`]).
pub fn check_packed_inclusion_proof(
    id: &Checksum256,
    packed: &[u8],
    block_id: &Checksum256,
) -> bool {
    packed_inclusion_proof_block(id, packed).as_ref() == Some(block_id)
}
