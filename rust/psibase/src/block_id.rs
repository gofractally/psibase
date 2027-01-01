//! Block ids, transaction ids and the block signature preimage
//! (C++ `block.hpp:400-469`, `common/src/block.cpp`).
#![allow(non_snake_case)]

use crate::{
    delta_commits_leaf, failed_events_leaf, sha256, subjective_data_hash, transaction_leaf, Block,
    BlockHeader, BlockInfo, BlockNum, Checksum256, SectionsDiffer, SignedTransaction,
    TransactionTree, TreeHash,
};

/// The id of a block: the SHA-256 of its header packed without `authCode`,
/// with the first four bytes replaced by the block number, big-endian.
/// Ids therefore sort by height and the number is readable from the id
/// ([`get_block_num`]).
pub fn block_id(header: &BlockHeader) -> Checksum256 {
    let mut id = BlockInfo::make_block_id(header);
    id[..4].copy_from_slice(&header.blockNum.to_be_bytes());
    id
}

/// THE RULE for the bytes of a consensus object that come from outside
/// (a peer, a block log, a record, a proof, a joiner's stream, a
/// snapshot): they are taken only if they are EXACTLY the packing of what
/// is read from them. No place the type does not have, no place at the
/// end that holds nothing, no byte that packing would not write. So one
/// value has one byte string, and a hash of the bytes as given is the hash
/// of the value packed (doc/consensus/header-v2.md, L2).
///
/// PSSZ itself lets a reader skip places it does not know
/// (`psio::from_pssz`): that is for services and their rows, not for what
/// nodes hash, sign and hand on.
///
/// A transaction inside (`Nested<Transaction>`) is carried as its bytes
/// and its id is the hash of those bytes: packing copies them, so this
/// holds the list around them and not their inside, which
/// `Nested`'s own validation and the signatures over those bytes do.
pub fn exact_pssz<T>(bytes: &[u8]) -> psio::pssz::PsszResult<T>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    // The rule is `exact_by_packing_again`: read, pack, compare. psio's
    // exact reader (`decode_strict`) refuses a place the type does not
    // have as it reads, at the cost of the read alone, and whatever it
    // takes is its own packing (held to the rule over the vectors and
    // every one-byte neighbour of them by this crate's tests, and on every
    // call in a build with debug assertions). It also looks inside a
    // packed value (a transaction), which the rule does not: so what it
    // refuses is not refused here, but decided by the rule.
    if let Ok(value) = psio::pssz::decode_strict::<psio::pssz::Pssz, T>(bytes) {
        debug_assert!(
            psio::to_pssz(&value) == bytes,
            "psio's exact reader took bytes that are not a packing"
        );
        return Ok(value);
    }
    exact_by_packing_again(bytes)
}

/// L3 as it is defined: the bytes are read and must be what packing the
/// value read gives. [`exact_pssz`] answers the same for every input.
fn exact_by_packing_again<T>(bytes: &[u8]) -> psio::pssz::PsszResult<T>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    let value: T = psio::from_pssz(bytes)?;
    if !exact_guard_is_off() && psio::to_pssz(&value) != bytes {
        return Err(NOT_EXACT);
    }
    Ok(value)
}

// The guard has no switch in a build of the library: only this crate's own
// unit tests (`cfg(test)`) can turn it off, to show L2 without L3
// (`tests::an_id_is_of_the_bytes_received_...`). A node's binary has
// neither the flag nor a read of it.
#[cfg(not(test))]
#[inline(always)]
const fn exact_guard_is_off() -> bool {
    false
}

#[cfg(test)]
thread_local! {
    static EXACT_GUARD_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn exact_guard_is_off() -> bool {
    EXACT_GUARD_OFF.with(|off| off.get())
}

/// Runs `f` on this thread with the guard L3 ([`exact_pssz`]) off.
#[cfg(test)]
fn with_the_exact_guard_off<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXACT_GUARD_OFF.with(|off| off.set(self.0));
        }
    }
    let _restore = Restore(EXACT_GUARD_OFF.with(|off| off.replace(true)));
    f()
}

/// Where a member's bytes lie in a packed record whose first `before`
/// members are variable-size (each an offset of four bytes in the fixed
/// part): the bytes of member `index`, which end where the next member's
/// begin. Offsets are from the start of the fixed part.
fn variable_member<'a>(
    packed: &'a [u8],
    index: usize,
    what: &'static str,
) -> Result<&'a [u8], PackedHeaderError> {
    let le32 = |at: usize| {
        packed
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let body = packed.get(4..).ok_or(PackedHeaderError(what))?;
    let start = le32(4 + 4 * index).ok_or(PackedHeaderError(what))?;
    let end = le32(4 + 4 * (index + 1)).ok_or(PackedHeaderError(what))?;
    body.get(start..end).ok_or(PackedHeaderError(what))
}

/// The header's bytes as they lie in a packed [`Block`]: its first
/// member, up to where `transactions` begins. Nothing is copied.
pub fn packed_block_header_bytes(block: &[u8]) -> Result<&[u8], PackedHeaderError> {
    variable_member(block, 0, "the bytes are not those of a block")
}

/// The block's bytes as they lie in a packed [`crate::SignedBlock`]: its
/// first member, up to where `signature` begins.
pub fn packed_signed_block_block_bytes(signed: &[u8]) -> Result<&[u8], PackedHeaderError> {
    variable_member(signed, 0, "the bytes are not those of a signed block")
}

/// A packed [`crate::SignedBlock`] without its `auxConsensusData`: the
/// block's bytes and the signature's bytes as they lie in `signed`, in a
/// record of those two members (a last member that is absent has no
/// place in the fixed part). For bytes that are exactly a signed block's
/// packing ([`exact_pssz`]).
pub fn packed_signed_block_without_data(signed: &[u8]) -> Result<Vec<u8>, PackedHeaderError> {
    const NOT: PackedHeaderError = PackedHeaderError("the bytes are not those of a signed block");
    let le32 = |at: usize| {
        signed
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let fixed = le32(0).ok_or(NOT)?;
    let body = signed.get(4..).ok_or(NOT)?;
    let block = packed_signed_block_block_bytes(signed)?;
    let start = le32(8).ok_or(NOT)?;
    // (the signature ends where the data begins, or where the record
    // does if it has no data)
    let end = if fixed >= 12 {
        le32(12).ok_or(NOT)?
    } else {
        body.len()
    };
    let signature = body.get(start..end).ok_or(NOT)?;
    let mut packed = Vec::with_capacity(12 + block.len() + signature.len());
    packed.extend_from_slice(&8u32.to_le_bytes());
    packed.extend_from_slice(&8u32.to_le_bytes());
    packed.extend_from_slice(&((8 + block.len()) as u32).to_le_bytes());
    packed.extend_from_slice(block);
    packed.extend_from_slice(signature);
    Ok(packed)
}

/// The header's bytes as they lie in a packed [`crate::SignedBlock`].
pub fn packed_signed_block_header_bytes(signed: &[u8]) -> Result<&[u8], PackedHeaderError> {
    packed_block_header_bytes(packed_signed_block_block_bytes(signed)?)
}

/// The head block of a packed [`crate::StatusRow`] as it lies in the
/// row's bytes: the header's bytes and the id the row gives it. `None`:
/// the row has no head. For bytes that are exactly a status row's packing
/// ([`exact_pssz`]); nothing is copied but the id.
pub fn packed_status_head(row: &[u8]) -> Result<Option<(&[u8], Checksum256)>, PackedHeaderError> {
    const NOT: PackedHeaderError = PackedHeaderError("the bytes are not those of a status row");
    let le32 = |bytes: &[u8], at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    // chainId (32 bytes, in place), current, head, consensus
    let body = row.get(4..).ok_or(NOT)?;
    let (start, end) = (le32(body, 36).ok_or(NOT)?, le32(body, 40).ok_or(NOT)?);
    if end < start {
        return Err(NOT);
    }
    match body.get(start..end).ok_or(NOT)? {
        [] => Ok(None),
        info => {
            // header, blockId (32 bytes, in place)
            let body = info.get(4..).ok_or(NOT)?;
            let header = body.get(le32(body, 0).ok_or(NOT)?..).ok_or(NOT)?;
            let id: [u8; 32] = body.get(4..36).ok_or(NOT)?.try_into().map_err(|_| NOT)?;
            Ok(Some((header, id.into())))
        }
    }
}

/// The members of a packed [`Block`] as they lie in its bytes
/// ([`packed_block_parts`]). Nothing is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedBlockParts<'a> {
    pub header: &'a [u8],
    /// The packing of the list of transactions.
    pub transactions: &'a [u8],
    /// The packing of the list of subjective data.
    pub subjective_data: &'a [u8],
    pub proof_hash: &'a [u8],
    /// The packing of the list of proofs, where the block has the section.
    pub proofs: Option<&'a [u8]>,
    /// The record of failed events, where the block has one.
    pub failed_events: Option<&'a [u8]>,
    /// The packing of the list of commits to delta sets, where the block
    /// has them: what `trxHash` covers (P: the bytes received).
    pub delta_commits: Option<&'a [u8]>,
}

/// Where the members of a packed [`Block`] lie. For bytes that are
/// exactly a block's packing ([`exact_pssz`]: members in order, nothing
/// between them); anything else that is found on the way is refused.
pub fn packed_block_parts(block: &[u8]) -> Result<PackedBlockParts<'_>, PackedHeaderError> {
    const NOT: PackedHeaderError = PackedHeaderError("the bytes are not those of a block");
    // header, transactions, subjectiveData, proofHash (32 bytes, in
    // place), proofs, failedEvents, deltaCommits
    const SLOTS: [usize; 6] = [0, 4, 8, 44, 48, 52];
    const REQUIRED: usize = 44;
    let le32 = |bytes: &[u8], at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let fixed = le32(block, 0).ok_or(NOT)?;
    let body = block.get(4..).ok_or(NOT)?;
    if fixed < REQUIRED || fixed > body.len() || fixed > SLOTS[5] + 4 || (fixed - REQUIRED) % 4 != 0
    {
        return Err(NOT);
    }
    let present = SLOTS.iter().filter(|slot| **slot + 4 <= fixed).count();
    let mut members: [Option<&[u8]>; 6] = [None; 6];
    for index in 0..present {
        let start = le32(body, SLOTS[index]).ok_or(NOT)?;
        let end = if index + 1 < present {
            le32(body, SLOTS[index + 1]).ok_or(NOT)?
        } else {
            body.len()
        };
        if start < fixed || end < start {
            return Err(NOT);
        }
        members[index] = Some(body.get(start..end).ok_or(NOT)?);
    }
    // An optional list: `00`, or `01` and the list's packing.
    fn optional(member: Option<&[u8]>) -> Result<Option<&[u8]>, PackedHeaderError> {
        match member {
            None | Some([0]) => Ok(None),
            Some([1, rest @ ..]) => Ok(Some(rest)),
            Some(_) => Err(PackedHeaderError("the bytes are not those of a block")),
        }
    }
    Ok(PackedBlockParts {
        header: members[0].ok_or(NOT)?,
        transactions: members[1].ok_or(NOT)?,
        subjective_data: members[2].ok_or(NOT)?,
        proof_hash: &body[12..44],
        proofs: optional(members[3])?,
        failed_events: optional(members[4])?,
        delta_commits: optional(members[5])?,
    })
}

/// The refusal of [`exact_pssz`].
pub const NOT_EXACT: psio::pssz::PsszError =
    psio::pssz::PsszError::new("its bytes are not exactly the packing of what they hold");

/// The refusal of a proof of any bytes for a claim that names no service
/// (L4 of doc/consensus/header-v2.md): such a claim has exactly the empty
/// proof.
pub const NO_SERVICE_PROOF: &str = "a claim that names no service has the empty proof";

/// Why bytes are not a packed [`BlockHeader`]
/// ([`header_without_auth_code`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedHeaderError(pub &'static str);

impl core::fmt::Display for PackedHeaderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "not a packed block header: {}", self.0)
    }
}

impl std::error::Error for PackedHeaderError {}

/// The fixed-size members of a packed header, `previous` to
/// `eventMerkleRoot`: 152 bytes after the four of the fixed part's size.
const HEADER_FIXED_MEMBERS: usize = 152;
/// The places after them, in order: `newConsensus`, `authCode`,
/// `previousDelta`, `deltaSet`, `deploymentRoot`.
const AUTH_CODE_PLACE: usize = 1;
const KNOWN_PLACES: usize = 5;

/// The bytes a block's id is the hash of (`hashed` of
/// doc/consensus/header-v2.md, section 2), from a header's packed bytes:
/// the header packed with `authCode` absent and every other member as it
/// is, including all delta and deployment commitments. The bytes must be exactly the packing
/// of the header ([`exact_pssz`]): a member this build does not know (a
/// place after `deploymentRoot`) is refused, as a place at the end that holds
/// nothing is.
///
/// Borrowed when the bytes are that already (a header without
/// `authCode`: a light record's, the first block's). Otherwise:
///
/// * `authCode` is the last place the header has: the place is dropped,
///   and that of `newConsensus` before it if that member is absent (PSSZ
///   leaves absent optionals at the end out);
/// * a place follows it: the code is replaced by the
///   one byte `00`, and the places after it point that much earlier.
///
/// THE ONE implementation of the rule: [`block_id`] and
/// [`BlockInfo::make_block_id`] are this function on the header they
/// pack. An error, never a panic, for bytes that are not a packed header.
pub fn header_without_auth_code(
    packed: &[u8],
) -> Result<std::borrow::Cow<'_, [u8]>, PackedHeaderError> {
    use std::borrow::Cow;
    let err = |why| Err(PackedHeaderError(why));
    // The members are held to their types here; what follows finds where
    // they lie.
    if psio::validate_pssz::<BlockHeader>(packed).is_err() {
        return err("its bytes are not those of a header");
    }
    // And the bytes are the packing of that header and nothing else
    // ([`exact_pssz`]): a place this node does not know, or a place at the
    // end that holds nothing, would give one header two byte strings and
    // two hashes.
    if exact_pssz::<BlockHeader>(packed).is_err() {
        return err("its bytes are not exactly the packing of the header they hold");
    }
    // (From here on only the bytes given are read: with the guard off, in
    // a test, the answer is still made of them.)
    let le32 = |at: usize| {
        u32::from_le_bytes([packed[at], packed[at + 1], packed[at + 2], packed[at + 3]]) as usize
    };
    if packed.len() < 4 + HEADER_FIXED_MEMBERS {
        return err("it ends before its fixed members do");
    }
    let fixed = le32(0);
    if fixed < HEADER_FIXED_MEMBERS || (fixed - HEADER_FIXED_MEMBERS) % 4 != 0 {
        return err("the size of its fixed part is not that of a header");
    }
    if fixed > packed.len() - 4 {
        return err("it ends in its fixed part");
    }
    // Offsets and lengths below are from the start of the fixed part.
    let body = &packed[4..];
    let places = (fixed - HEADER_FIXED_MEMBERS) / 4;
    let offset = |place: usize| le32(4 + HEADER_FIXED_MEMBERS + 4 * place);
    // Where the bytes of a place end: where the next begin, or the header.
    let end = |place: usize| {
        if place + 1 < places {
            offset(place + 1)
        } else {
            body.len()
        }
    };
    let mut at = fixed;
    for place in 0..places {
        // (In order, without gaps: the first begins where the fixed part
        // ends, each next where the one before ended.)
        if offset(place) != at {
            return err("a member is not where the one before it ends");
        }
        at = end(place);
        if at < offset(place) || at > body.len() {
            return err("a member ends outside the header");
        }
    }
    if places == 0 && body.len() != fixed {
        return err("bytes follow its last member");
    }
    if (1..=KNOWN_PLACES).contains(&places) && end(places - 1) == offset(places - 1) {
        return err("its last member is absent and has a place");
    }
    if places <= AUTH_CODE_PLACE {
        return Ok(Cow::Borrowed(packed));
    }
    let code = &body[offset(AUTH_CODE_PLACE)..end(AUTH_CODE_PLACE)];
    let put32 = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u32).to_le_bytes());
    if places == AUTH_CODE_PLACE + 1 {
        // The last place: present (checked above), so `01` and the code.
        if code[0] != 1 {
            return err("authCode is neither absent nor present");
        }
        let consensus = &body[fixed..offset(AUTH_CODE_PLACE)];
        let mut out = Vec::with_capacity(4 + HEADER_FIXED_MEMBERS + 4 + consensus.len());
        if consensus.is_empty() {
            put32(&mut out, HEADER_FIXED_MEMBERS);
            out.extend_from_slice(&body[..HEADER_FIXED_MEMBERS]);
        } else {
            put32(&mut out, HEADER_FIXED_MEMBERS + 4);
            out.extend_from_slice(&body[..HEADER_FIXED_MEMBERS]);
            put32(&mut out, HEADER_FIXED_MEMBERS + 4);
            out.extend_from_slice(consensus);
        }
        return Ok(Cow::Owned(out));
    }
    match code {
        [0] => Ok(Cow::Borrowed(packed)),
        [1, ..] => {
            let less = code.len() - 1;
            let mut out = Vec::with_capacity(packed.len() - less);
            out.extend_from_slice(&packed[..4 + HEADER_FIXED_MEMBERS + 4 * (AUTH_CODE_PLACE + 1)]);
            for place in AUTH_CODE_PLACE + 1..places {
                put32(&mut out, offset(place) - less);
            }
            out.extend_from_slice(&body[fixed..offset(AUTH_CODE_PLACE)]);
            out.push(0);
            out.extend_from_slice(&body[end(AUTH_CODE_PLACE)..]);
            Ok(Cow::Owned(out))
        }
        _ => err("authCode is neither absent nor present"),
    }
}

/// The block number of a packed header: its second member.
pub fn packed_header_block_num(packed: &[u8]) -> Result<BlockNum, PackedHeaderError> {
    match packed.get(4 + 32..4 + 36) {
        Some(bytes) => Ok(BlockNum::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3],
        ])),
        None => Err(PackedHeaderError("it ends before its fixed members do")),
    }
}

/// The id of the block whose header these packed bytes are, with or
/// without `authCode`: the SHA-256 of [`header_without_auth_code`], with
/// the block number, most significant byte first, over its first four
/// bytes. For a light record's header, which is those bytes already, it
/// is the hash of the bytes as stored.
pub fn packed_header_block_id(packed: &[u8]) -> Result<Checksum256, PackedHeaderError> {
    let mut id = sha256(&header_without_auth_code(packed)?);
    id[..4].copy_from_slice(&packed_header_block_num(packed)?.to_be_bytes());
    Ok(id)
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

/// The id of a transaction in a block's `transactions` section.
pub fn packed_transaction_id(trx: &psio::pssz::Nested<crate::Transaction>) -> Checksum256 {
    sha256(trx.bytes())
}

impl BlockInfo {
    /// C++ `BlockInfo(const BlockHeader&)`. The stored header is the one
    /// given, `authCode` included; the node removes it where it stores the
    /// head (`BlockContext::writeRevision`).
    pub fn new(header: BlockHeader) -> Self {
        let blockId = block_id(&header);
        BlockInfo { header, blockId }
    }

    /// P: the header and id of a header that came as bytes (a block's, a
    /// stored row's, a record's, a proof's). The id is the hash of THOSE
    /// bytes, with `authCode` cut out of them if it is there
    /// ([`packed_header_block_id`]); the header is read from them and
    /// never packed again. Refused unless the bytes are exactly a packed
    /// header (G).
    pub fn from_packed(header: &[u8]) -> Result<Self, PackedHeaderError> {
        let blockId = packed_header_block_id(header)?;
        let header = psio::from_pssz(header)
            .map_err(|_| PackedHeaderError("its bytes are not those of a header"))?;
        Ok(BlockInfo { header, blockId })
    }

    /// C++ `BlockInfo(const Block&)`.
    pub fn from_block(block: &Block) -> Self {
        Self::new(block.header.clone())
    }

    /// The hash an id is made from, before the block number is written over
    /// its first four bytes (C++ `BlockInfo::makeBlockId`).
    pub fn make_block_id(header: &BlockHeader) -> Checksum256 {
        // (A header with authCode, megabytes of wasm at times, is packed
        // with it and the code then left out: such a block is rare, and
        // the rule is in one place.)
        let packed = psio::to_pssz(header);
        let hashed = header_without_auth_code(&packed).expect("a header this library packed");
        sha256(&hashed)
    }
}

/// The two things a block's header holds of its body, fed one
/// transaction at a time (doc/consensus/block-sections.md, section 2):
/// the tree over the block's leaves ([`TransactionTree`]) and the hash of
/// its proofs ([`ProofHasher`]). The header's `trxHash` is the SHA-256 of
/// the tree's root and that hash ([`trx_hash_of`]).
///
/// It is made with the header's `previous`, which every node of the tree
/// is mixed with: a block builder makes it when the block is started.
///
/// A producer feeds a transaction when it is applied to the block it
/// builds, so finishing the block hashes the few nodes of the root and
/// nothing of the body; a node that executes a block which was not held
/// to its header on arrival feeds each transaction as it applies it.
#[derive(Clone)]
pub struct BlockHashes {
    execution: TransactionTree,
    proofs: ProofHasher,
}

/// The hash of a block's proofs section, fed one transaction at a time:
/// the SHA-256 of `list(proofs)` of each transaction in order, with
/// `le32(n)` the four bytes of `n`, least significant first, and
/// `list(v) = le32(v.len())` followed, for each item of `v` in order, by
/// `le32(item.len())` and the item's bytes. Of nothing, for a block
/// without transactions. It needs nothing of the block but the proofs.
#[derive(Clone, Default)]
pub struct ProofHasher(sha2::Sha256);

impl ProofHasher {
    /// The proofs of the next transaction.
    pub fn push(&mut self, proofs: &[Vec<u8>]) {
        feed_list(&mut self.0, proofs);
    }

    pub fn proof_hash(&self) -> Checksum256 {
        use sha2::Digest;
        self.0.clone().finalize().into()
    }
}

fn feed(hash: &mut sha2::Sha256, bytes: &[u8]) {
    use sha2::Digest;
    hash.update((bytes.len() as u32).to_le_bytes());
    hash.update(bytes);
}

pub(crate) fn feed_list(hash: &mut sha2::Sha256, items: &[Vec<u8>]) {
    use sha2::Digest;
    hash.update((items.len() as u32).to_le_bytes());
    for item in items {
        feed(hash, item);
    }
}

/// `trxHash` of a block's body: the SHA-256 of the root of its tree as
/// it is (no bytes for a block without a leaf, 32 for one leaf, 16 for
/// more) and then `proofHash`. So 32, 64 or 48 bytes are hashed, and no
/// two shapes of a root give the same bytes to hash.
pub fn trx_hash_of(execution_root: Option<&TreeHash>, proof_hash: &Checksum256) -> Checksum256 {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    if let Some(root) = execution_root {
        hash.update(root.as_bytes());
    }
    hash.update(proof_hash);
    hash.finalize().into()
}

impl BlockHashes {
    /// For the block after `previous`: the header's member, the id of
    /// the block before (32 zero bytes in a chain's first block).
    pub fn new(previous: Checksum256) -> Self {
        BlockHashes {
            execution: TransactionTree::new(previous),
            proofs: ProofHasher::default(),
        }
    }

    /// The leaf of a transaction, from its packed bytes and its
    /// subjective data. The transaction is hashed here, for its id:
    /// where the id is known, [`Self::push_transaction_id`].
    pub fn push_transaction(&mut self, transaction: &[u8], subjective: &[Vec<u8>]) {
        self.push_transaction_id(&sha256(transaction), subjective);
    }

    /// The leaf of a transaction whose id the caller has (the SHA-256 of
    /// its packed bytes as the block holds them).
    pub fn push_transaction_id(&mut self, id: &Checksum256, subjective: &[Vec<u8>]) {
        self.execution
            .push(transaction_leaf(id, &subjective_data_hash(subjective)));
    }

    /// The leaf of the block's record of failed events, after its last
    /// transaction. A block without the section feeds nothing.
    pub fn push_failed_events(&mut self, record: &[u8]) {
        self.execution.push(failed_events_leaf(record));
    }

    /// The leaf of the block's commits to delta sets (the PSSZ of the
    /// list), after its last transaction and its record of failed
    /// events. A block without the section feeds nothing.
    pub fn push_delta_commits(&mut self, packed: &[u8]) {
        self.execution.push(delta_commits_leaf(packed));
    }

    /// The proofs of one transaction.
    pub fn push_proofs(&mut self, proofs: &[Vec<u8>]) {
        self.proofs.push(proofs);
    }

    /// A transaction of a block (its `subjectiveData` absent counts as
    /// none).
    pub fn push(&mut self, trx: &SignedTransaction) {
        self.push_transaction(
            trx.transaction.bytes(),
            trx.subjectiveData.as_deref().unwrap_or_default(),
        );
        self.push_proofs(&trx.proofs);
    }

    /// The root of the tree over what was fed: `None` for no leaf.
    pub fn execution_root(&self) -> Option<TreeHash> {
        self.execution.root()
    }

    pub fn proof_hash(&self) -> Checksum256 {
        self.proofs.proof_hash()
    }

    /// The header's `trxHash` for a block whose three sections were fed.
    pub fn trx_hash(&self) -> Checksum256 {
        trx_hash_of(self.execution_root().as_ref(), &self.proof_hash())
    }
}

/// The leaves of a block's tree, in order: one for each transaction,
/// then one for its record of failed events if it has one, then one for
/// its commits to delta sets if it has them. What a path is made from
/// ([`transaction_tree_path`]). An error if the two sections differ in
/// length.
pub fn transaction_tree_leaves(block: &Block) -> Result<Vec<Checksum256>, SectionsDiffer> {
    transaction_tree_leaves_with(
        block,
        block
            .deltaCommits
            .as_ref()
            .map(|commits| psio::to_pssz(commits))
            .as_deref(),
    )
}

/// [`transaction_tree_leaves`] of a block that was received, with its
/// part of commits to delta sets as it lies in the bytes received
/// ([`PackedBlockParts::delta_commits`]): P, the leaf is of the bytes
/// received, not of the commits packed again.
pub fn transaction_tree_leaves_with(
    block: &Block,
    delta_commits: Option<&[u8]>,
) -> Result<Vec<Checksum256>, SectionsDiffer> {
    if block.transactions.len() != block.subjectiveData.len() {
        return Err(SectionsDiffer);
    }
    let mut leaves = Vec::with_capacity(block.transactions.len() + 2);
    for (trx, subjective) in block.transactions.iter().zip(&block.subjectiveData) {
        leaves.push(transaction_leaf(
            &packed_transaction_id(trx),
            &subjective_data_hash(subjective),
        ));
    }
    if let Some(record) = &block.failedEvents {
        leaves.push(failed_events_leaf(record));
    }
    if let Some(commits) = delta_commits {
        leaves.push(delta_commits_leaf(commits));
    }
    Ok(leaves)
}

/// The root of the tree of a block's body: over its transactions with
/// their subjective data and, where the block has them, its record of
/// failed events and its commits to delta sets. `Ok(None)`: the block has
/// no leaf. An error if the two sections differ in length.
pub fn execution_root(block: &Block) -> Result<Option<TreeHash>, SectionsDiffer> {
    execution_root_with(
        block,
        block
            .deltaCommits
            .as_ref()
            .map(|commits| psio::to_pssz(commits))
            .as_deref(),
    )
}

/// [`execution_root`] of a block that was received, with its part of
/// commits to delta sets as it lies in the bytes received
/// ([`PackedBlockParts::delta_commits`]): P, the root is over the bytes
/// received, not over the commits packed again.
pub fn execution_root_with(
    block: &Block,
    delta_commits: Option<&[u8]>,
) -> Result<Option<TreeHash>, SectionsDiffer> {
    if block.transactions.len() != block.subjectiveData.len() {
        return Err(SectionsDiffer);
    }
    let mut tree = TransactionTree::new(block.header.previous);
    for (trx, subjective) in block.transactions.iter().zip(&block.subjectiveData) {
        tree.push(transaction_leaf(
            &packed_transaction_id(trx),
            &subjective_data_hash(subjective),
        ));
    }
    if let Some(record) = &block.failedEvents {
        tree.push(failed_events_leaf(record));
    }
    if let Some(commits) = delta_commits {
        tree.push(delta_commits_leaf(commits));
    }
    Ok(tree.root())
}

/// The hash of a proofs section: what a block's `proofHash` holds.
pub fn proof_hash(proofs: &[Vec<Vec<u8>>]) -> Checksum256 {
    let mut hasher = ProofHasher::default();
    for p in proofs {
        hasher.push(p);
    }
    hasher.proof_hash()
}

/// `trxHash` of a block's body: what its header must hold. From the first
/// two sections, the sections after the proofs, the header's `previous`
/// and `proofHash`; the proofs section is not read. `None` if the two
/// sections differ in length.
pub fn trx_hash(block: &Block) -> Option<Checksum256> {
    let root = execution_root(block).ok()?;
    Some(trx_hash_of(root.as_ref(), &block.proofHash))
}

/// Whether the body of a block is the one its header names: the sections
/// have one entry for each transaction, `trxHash` is theirs and, where the
/// proofs section is there, `proofHash` is its. This is all a node can say
/// of a block's body without executing it, and it needs the header only.
pub fn body_matches_header(block: &Block) -> bool {
    block.check_sections().is_ok()
        && trx_hash(block) == Some(block.header.trxHash)
        && block
            .proofs
            .as_ref()
            .map_or(true, |p| proof_hash(p) == block.proofHash)
}

/// [`body_matches_header`] for a block that was received, given its
/// packed bytes (those of the [`Block`], the block read from them): the
/// part of commits to delta sets is hashed as it lies in those bytes.
pub fn received_body_matches_header(block: &Block, packed: &[u8]) -> bool {
    let Ok(parts) = packed_block_parts(packed) else {
        return false;
    };
    block.check_sections().is_ok()
        && parts.delta_commits.is_some() == block.deltaCommits.is_some()
        && execution_root_with(block, parts.delta_commits)
            .is_ok_and(|root| trx_hash_of(root.as_ref(), &block.proofHash) == block.header.trxHash)
        && block
            .proofs
            .as_ref()
            .map_or(true, |p| proof_hash(p) == block.proofHash)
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
        data[4..].copy_from_slice(&blockId[..]);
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
        let info = BlockSignatureInfo::new(&[0x11; 32].into());
        assert_eq!(&info.data[..4], b"\x00\xce\xa8B");
        assert_eq!(&info.data[4..], &[0x11; 32]);
    }

    /// The header as it was before `trxHash`: what a service compiled
    /// then reads a header as.
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    struct HeaderBefore {
        previous: Checksum256,
        blockNum: BlockNum,
        time: crate::BlockTime,
        producer: crate::AccountNumber,
        term: crate::TermNum,
        commitNum: BlockNum,
        consensusState: Checksum256,
        trxMerkleRoot: Checksum256,
        eventMerkleRoot: Checksum256,
        newConsensus: Option<crate::Consensus>,
        authCode: Option<Vec<crate::BlockHeaderCode>>,
    }

    #[test]
    fn deployment_root_is_signed_across_all_optional_slot_combinations() {
        for mask in 0..16 {
            let mut header = BlockHeader {
                blockNum: 17,
                newConsensus: (mask & 1 != 0).then(crate::Consensus::default),
                authCode: (mask & 2 != 0).then(|| {
                    vec![crate::BlockHeaderCode {
                        vmType: 0,
                        vmVersion: 1,
                        code: vec![10, 11, 12],
                    }]
                }),
                previousDelta: (mask & 4 != 0).then(crate::StateDeltaRef::default),
                deltaSet: (mask & 8 != 0).then(|| crate::DeltaSetRef {
                    through: 15,
                    id: [5; 32].into(),
                }),
                ..Default::default()
            };
            let old = psio::to_pssz(&header);
            let old_id = block_id(&header);
            header.deploymentRoot = Some([0; 32].into());
            let bytes = psio::to_pssz(&header);
            assert_eq!(bytes[0], 172);
            let decoded: BlockHeader = crate::exact_pssz(&bytes).unwrap();
            assert_eq!(decoded, header);
            let reader: HeaderBefore = psio::from_pssz(&bytes).unwrap();
            assert_eq!(reader.newConsensus, header.newConsensus);
            assert_eq!(reader.authCode, header.authCode);
            let without = BlockHeader {
                authCode: None,
                ..header.clone()
            };
            assert_eq!(
                &header_without_auth_code(&bytes).unwrap()[..],
                psio::to_pssz(&without)
            );
            let id = packed_header_block_id(&bytes).unwrap();
            assert_eq!(id, block_id(&without));
            assert_ne!(id, old_id);
            header.deploymentRoot = Some([1; 32].into());
            assert_ne!(id, block_id(&header));
            header.deploymentRoot = None;
            assert_eq!(old, psio::to_pssz(&header));
        }
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// (name, header, hashed, id) of doc/consensus/vectors/block-header-v2.json
    /// L2 on its own: with the guard of L3 off (this test module's switch), bytes that are
    /// not the packing of what they hold are let in, and every id is still
    /// that of the bytes received, never of the header packed again. And with
    /// G on, each of those places refuses the same bytes. One assertion a
    /// place: a header's bytes, a signed block's (what `ForkDb::insert` is
    /// given and a proof's `changes` hold), a stored block row's.
    #[test]
    fn an_id_is_of_the_bytes_received_and_bytes_that_are_not_exact_are_refused() {
        use crate::{Block, SignedBlock};
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/block-header-v2.json"
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let id_of = |hashed: &[u8], num: u32| {
            let mut id = sha256(hashed);
            id[..4].copy_from_slice(&num.to_be_bytes());
            id
        };
        let mut shown = 0;
        for form in file["refused"].as_array().unwrap() {
            if !form["aReaderThatSkipsReadsIt"].as_bool().unwrap() {
                continue;
            }
            shown += 1;
            let name = form["name"].as_str().unwrap();
            let bytes = unhex(form["bytes"].as_str().unwrap());
            let header: BlockHeader = psio::from_pssz(&bytes).unwrap();
            // (none of these has authCode: what is hashed is the bytes)
            let received = id_of(&bytes, header.blockNum);
            let repacked = block_id(&header);
            assert_ne!(received, repacked, "{name}");

            // the header inside a signed block and inside a stored row, as a
            // writer of those bytes would have put it there
            let block = Block {
                header: header.clone(),
                proofs: Some(Vec::new()),
                ..Default::default()
            };
            let exact_signed = psio::to_pssz(&SignedBlock {
                block: block.clone(),
                signature: vec![1, 2, 3],
                auxConsensusData: None,
            });
            let exact_header = psio::to_pssz(&header);
            let splice = |whole: &[u8], inner_at: usize| {
                // the header's bytes replaced by the form's: every offset
                // after it that much later
                let mut out = whole[..inner_at].to_vec();
                out.extend_from_slice(&bytes);
                out.extend_from_slice(&whole[inner_at + exact_header.len()..]);
                out
            };
            let at = exact_signed
                .windows(exact_header.len())
                .position(|w| w == exact_header)
                .unwrap();
            let mut signed = splice(&exact_signed, at);
            // (the lengths around the header: the offsets of the block's
            // members after it, and of the signed block's after the block)
            let grow = (bytes.len() - exact_header.len()) as u32;
            let add = |out: &mut Vec<u8>, at: usize| {
                let n = u32::from_le_bytes(out[at..at + 4].try_into().unwrap()) + grow;
                out[at..at + 4].copy_from_slice(&n.to_le_bytes());
            };
            // SignedBlock: fixed part at 4: block, signature[, aux]
            add(&mut signed, 8);
            let block_at = 4 + u32::from_le_bytes(signed[4..8].try_into().unwrap()) as usize;
            // Block: fixed part at block_at + 4: header, transactions,
            // subjectiveData, proofHash (32), proofs
            add(&mut signed, block_at + 8);
            add(&mut signed, block_at + 12);
            add(&mut signed, block_at + 48);
            let mut row = crate::to_stored_with(&block, None);
            let row_at = row
                .windows(exact_header.len())
                .position(|w| w == exact_header)
                .unwrap();
            assert_eq!(row_at, 5);
            row = splice(&row, row_at);
            row[1..5].copy_from_slice(&(bytes.len() as u32).to_le_bytes());

            // G: refused at each place
            assert!(crate::packed_header_block_id(&bytes).is_err(), "{name}");
            assert!(BlockInfo::from_packed(&bytes).is_err(), "{name}");
            assert!(crate::exact_pssz::<SignedBlock>(&signed).is_err(), "{name}");
            assert!(
                crate::packed_signed_block_header_bytes(&signed)
                    .and_then(crate::packed_header_block_id)
                    .is_err(),
                "{name}"
            );
            assert!(crate::stored_block_id(&row).is_err(), "{name}");
            assert!(crate::stored_header(&row).is_err(), "{name}");
            assert!(crate::from_stored(&row).is_err(), "{name}");

            // P: with G off the same bytes are read, and the id is theirs
            with_the_exact_guard_off(|| {
                assert_eq!(
                    crate::packed_header_block_id(&bytes).unwrap(),
                    received,
                    "{name}"
                );
                let info = BlockInfo::from_packed(&bytes).unwrap();
                assert_eq!((info.blockId, &info.header), (received, &header), "{name}");
                let read: SignedBlock = crate::exact_pssz(&signed).unwrap();
                assert_eq!(read.block.header, header, "{name}");
                let inside = crate::packed_signed_block_header_bytes(&signed).unwrap();
                assert_eq!(inside, &bytes[..], "{name}");
                assert_eq!(
                    crate::packed_header_block_id(inside).unwrap(),
                    received,
                    "{name}"
                );
                assert_eq!(crate::stored_block_id(&row).unwrap(), received, "{name}");
                assert_eq!(crate::stored_header(&row).unwrap(), header, "{name}");
            });
            // (and the guard is on again)
            assert!(crate::packed_header_block_id(&bytes).is_err(), "{name}");
        }
        assert!(shown >= 7);

        // The headers of the file, with authCode too: the id of the bytes as
        // they lie in a signed block is the file's.
        for case in file["cases"]
            .as_array()
            .unwrap()
            .iter()
            .chain(file["deploymentCases"].as_array().unwrap())
        {
            let header: BlockHeader =
                psio::from_pssz(&unhex(case["header"].as_str().unwrap())).unwrap();
            let signed = psio::to_pssz(&SignedBlock {
                block: Block {
                    header,
                    proofs: Some(Vec::new()),
                    ..Default::default()
                },
                signature: vec![1],
                auxConsensusData: Some(vec![2]),
            });
            let inside = crate::packed_signed_block_header_bytes(&signed).unwrap();
            assert_eq!(hex(inside), case["header"].as_str().unwrap());
            assert_eq!(
                hex(&crate::packed_header_block_id(inside).unwrap()[..]),
                case["id"].as_str().unwrap()
            );
        }
    }

    fn header_vectors() -> Vec<(String, Vec<u8>, Vec<u8>, Vec<u8>)> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/block-header-v2.json"
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 7);
        cases
            .iter()
            .chain(file["deploymentCases"].as_array().unwrap())
            .map(|case| {
                let bytes = |name: &str| unhex(case[name].as_str().unwrap());
                (
                    case["name"].as_str().unwrap().to_string(),
                    bytes("header"),
                    bytes("hashed"),
                    bytes("id"),
                )
            })
            .collect()
    }

    /// `header_without_auth_code` and `packed_header_block_id` on every
    /// case of the vectors: from the header as a block has it, and from
    /// the bytes that are hashed.
    #[test]
    fn the_hashed_bytes_and_the_id_come_from_the_packed_header() {
        use std::borrow::Cow;
        for (name, header, hashed, id) in header_vectors() {
            let got = header_without_auth_code(&header).unwrap();
            assert_eq!(&got[..], &hashed[..], "{name}");
            // Copied only where there is a code to leave out.
            assert_eq!(matches!(got, Cow::Borrowed(_)), header == hashed, "{name}");
            assert_eq!(
                packed_header_block_id(&header).unwrap().to_vec(),
                id,
                "{name}"
            );

            // Bytes that lack authCode already come back as they are, and
            // their id is the hash of them as they are.
            let again = header_without_auth_code(&hashed).unwrap();
            assert!(matches!(again, Cow::Borrowed(_)), "{name}");
            assert_eq!(&again[..], &hashed[..], "{name}");
            assert_eq!(
                packed_header_block_id(&hashed).unwrap().to_vec(),
                id,
                "{name}"
            );
            let mut plain = sha256(&hashed);
            plain[..4].copy_from_slice(&packed_header_block_num(&hashed).unwrap().to_be_bytes());
            assert_eq!(plain.to_vec(), id, "{name}");

            // It is what the id of the decoded header is made with.
            let decoded: BlockHeader = psio::from_pssz(&header).unwrap();
            assert_eq!(block_id(&decoded).to_vec(), id, "{name}");
            assert_eq!(
                BlockInfo::make_block_id(&decoded),
                sha256(&hashed),
                "{name}"
            );
            assert_eq!(
                packed_header_block_num(&header).unwrap(),
                decoded.blockNum,
                "{name}"
            );
        }
    }

    /// Bytes that are not a packed header are an error, not a panic: a
    /// header cut short anywhere, bytes after it, places that point
    /// elsewhere, an authCode that is neither absent nor present.
    #[test]
    fn what_is_not_a_packed_header_is_refused() {
        for (name, header, hashed, _) in header_vectors() {
            for bytes in [&header, &hashed] {
                let mut headers = 0;
                for cut in 0..bytes.len() {
                    let cut_short = &bytes[..cut];
                    // (A cut can leave a header: an authCode that is the
                    // last member, cut where a shorter code would end.
                    // Then the answer is that header's.)
                    match psio::from_pssz::<BlockHeader>(cut_short) {
                        Ok(decoded) if psio::to_pssz(&decoded) == cut_short => {
                            headers += 1;
                            let fixed = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                            assert!(cut > 4 + fixed, "{name} cut to {cut}");
                            let without = BlockHeader {
                                authCode: None,
                                ..decoded
                            };
                            assert_eq!(
                                &header_without_auth_code(cut_short).unwrap()[..],
                                &psio::to_pssz(&without)[..],
                                "{name} cut to {cut}"
                            );
                        }
                        _ => {
                            assert!(
                                header_without_auth_code(cut_short).is_err(),
                                "{name} cut to {cut}"
                            );
                            assert!(
                                packed_header_block_id(cut_short).is_err(),
                                "{name} cut to {cut}"
                            );
                        }
                    }
                }
                // Only a cut in the code itself, the header's last bytes,
                // leaves a header: none where the bytes hashed are cut.
                assert!(headers == 0 || bytes != &hashed, "{name}");
                // Every byte of the size and of the places changed: an
                // error or a header, never a panic.
                for at in (0..4).chain(
                    4 + HEADER_FIXED_MEMBERS
                        ..bytes.len().min(4 + HEADER_FIXED_MEMBERS + 4 * KNOWN_PLACES),
                ) {
                    for value in [0u8, 1, 0x7f, 0xff] {
                        let mut changed = bytes.to_vec();
                        changed[at] = value;
                        let _ = header_without_auth_code(&changed);
                    }
                }
            }
            // (previousDelta is 40 bytes or none; a first block's header
            // ends with its fixed members.)
            if matches!(header[0], 164 | 168 | 172) || header.len() == 4 + HEADER_FIXED_MEMBERS {
                let mut longer = header.clone();
                longer.push(0);
                assert!(
                    header_without_auth_code(&longer).is_err(),
                    "{name} with a byte after it"
                );
            }
        }
        assert_eq!(
            packed_header_block_num(&[0; 39]),
            Err(PackedHeaderError("it ends before its fixed members do"))
        );
        assert!(header_without_auth_code(&[]).is_err());

        // With previousDelta, an absent authCode is the one byte 00: a
        // place with no byte, or another first byte, is no header.
        let vectors = header_vectors();
        let (_, with_delta, ..) = vectors.iter().find(|v| v.0 == "previousDelta").unwrap();
        let code_at = with_delta.len() - 41;
        assert_eq!(with_delta[code_at], 0);
        let mut other = with_delta.clone();
        other[code_at] = 2;
        assert!(header_without_auth_code(&other).is_err());
        let mut none = with_delta.clone();
        none.remove(code_at);
        // (previousDelta's place then points one byte too far)
        assert!(header_without_auth_code(&none).is_err());
        let at = 4 + HEADER_FIXED_MEMBERS + 8;
        let moved = u32::from_le_bytes(none[at..at + 4].try_into().unwrap()) - 1;
        none[at..at + 4].copy_from_slice(&moved.to_le_bytes());
        assert!(header_without_auth_code(&none).is_err());
    }

    #[test]
    fn a_reader_of_the_header_as_it_was_finds_its_members() {
        // (... and before `previousDelta`: with or without that member.)
        for (consensus, code, delta) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (true, true, false),
            (false, false, true),
            (true, false, true),
            (false, true, true),
            (true, true, true),
        ] {
            let header = BlockHeader {
                previous: [1; 32].into(),
                blockNum: 9,
                time: crate::BlockTime::from_ticks(77),
                producer: crate::AccountNumber::from(5u64),
                term: 3,
                commitNum: 8,
                consensusState: [2; 32].into(),
                trxHash: [3; 32].into(),
                eventMerkleRoot: [4; 32].into(),
                newConsensus: consensus.then(crate::Consensus::default),
                authCode: code.then(|| {
                    vec![crate::BlockHeaderCode {
                        vmType: 0,
                        vmVersion: 1,
                        code: vec![6, 7],
                    }]
                }),
                previousDelta: delta.then(|| crate::StateDeltaRef {
                    id: [5; 32].into(),
                    size: 99,
                }),
                deltaSet: None,
                deploymentRoot: None,
            };
            let bytes = psio::to_pssz(&header);
            let before: HeaderBefore = psio::from_pssz(&bytes).unwrap();
            assert_eq!(before.trxMerkleRoot, header.trxHash);
            assert_eq!(before.eventMerkleRoot, header.eventMerkleRoot);
            assert_eq!(before.newConsensus, header.newConsensus);
            assert_eq!(before.authCode, header.authCode);
            if delta {
                // It reads what it knows, but what it packs again has
                // lost `previousDelta`: a reader that hashes a header it
                // has read and packed does not get the block's id.
                assert_ne!(psio::to_pssz(&before), bytes);
            } else {
                assert_eq!(psio::to_pssz(&before), bytes);
            }
        }
    }

    /// A body without a transaction has no leaf: no root, the proof hash
    /// of nothing, and `trxHash` the hash of that one hash, 32 bytes.
    #[test]
    fn an_empty_body_has_no_root() {
        let empty: Checksum256 = sha256(&[]);
        let hashes = BlockHashes::new([7; 32].into());
        assert_eq!(hashes.execution_root(), None);
        assert_eq!(hashes.proof_hash(), empty);
        assert_eq!(execution_root(&Block::default()), Ok(None));
        assert_eq!(proof_hash(&[]), empty);
        assert_eq!(hashes.trx_hash(), sha256(&empty[..]));
        // The header's hash is over the block's `proofHash` member, as it
        // is, with or without the proofs section.
        let block = Block {
            proofHash: empty,
            ..Default::default()
        };
        assert_eq!(trx_hash(&block), Some(sha256(&empty[..])));
        assert_eq!(
            trx_hash(&Block::default()),
            Some(sha256(&Checksum256::default()[..]))
        );
    }

    #[test]
    fn the_hashes_are_of_the_bytes_the_definition_lists() {
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(vec![1, 2, 3]),
            proofs: vec![vec![9], vec![]],
            subjectiveData: Some(vec![vec![7, 7]]),
        };
        let previous: Checksum256 = [0x5a; 32].into();
        let mut hashes = BlockHashes::new(previous);
        hashes.push(&trx);
        // One transaction: its leaf is the root, as it is.
        let id = sha256(&[1, 2, 3]);
        let subjective = sha256(&[1, 0, 0, 0, 2, 0, 0, 0, 7, 7]);
        let leaf = sha256(&[&[0][..], &id[..], &subjective[..]].concat());
        let proof = sha256(&[2, 0, 0, 0, 1, 0, 0, 0, 9, 0, 0, 0, 0]);
        assert_eq!(hashes.execution_root(), Some(TreeHash::Leaf(leaf)));
        assert_eq!(hashes.proof_hash(), proof);
        assert_eq!(hashes.trx_hash(), sha256(&[&leaf[..], &proof[..]].concat()));
        // The id is the caller's where the caller has it.
        let mut by_id = BlockHashes::new(previous);
        by_id.push_transaction_id(&id, &[vec![7, 7]]);
        assert_eq!(by_id.execution_root(), hashes.execution_root());
        // The record of failed events is a second leaf: a node of the
        // two, mixed with the block before, 16 bytes.
        let mut with_record = hashes.clone();
        with_record.push_failed_events(&[4, 5]);
        let node = sha256(
            &[
                &[1][..],
                &previous[..],
                &[1, 0, 0, 0, 0, 0, 0, 0],
                &leaf[..],
                &sha256(&[2, 4, 5])[..],
            ]
            .concat(),
        );
        assert_eq!(
            with_record.execution_root().unwrap().as_bytes(),
            &node[..16]
        );
        assert_eq!(
            with_record.trx_hash(),
            sha256(&[&node[..16], &proof[..]].concat())
        );

        let mut block = Block {
            proofs: Some(Vec::new()),
            ..Default::default()
        };
        block.header.previous = previous;
        block.push(trx.clone());
        block.proofHash = proof;
        block.header.trxHash = hashes.trx_hash();
        assert_eq!(execution_root(&block), Ok(Some(TreeHash::Leaf(leaf))));
        assert_eq!(proof_hash(block.proofs.as_ref().unwrap()), proof);
        assert!(body_matches_header(&block));
        // Without the section the block is still the header's.
        let mut light = block.clone().without_proofs();
        assert!(body_matches_header(&light));
        assert_eq!(block_id(&light.header), block_id(&block.header));
        // What stands for the section cannot be another hash,
        light.proofHash[0] ^= 1;
        assert!(!body_matches_header(&light));
        light.proofHash[0] ^= 1;
        // nor the rest of the body another body,
        light.subjectiveData[0][0][0] ^= 1;
        assert!(!body_matches_header(&light));
        // nor the section another section.
        let mut other = block.clone();
        other.proofs.as_mut().unwrap()[0][0][0] ^= 1;
        assert!(!body_matches_header(&other));
        // And taken apart it is the transactions it was made of.
        assert_eq!(block.take_transactions().collect::<Vec<_>>(), vec![trx]);
    }

    /// `exact_pssz` reads with psio's exact reader and falls back to the
    /// rule (read, pack, compare). Over the vectors, the refused forms, a
    /// block with transactions and every one-byte neighbour, cut and tail
    /// of each: whatever the exact reader takes the rule takes, and
    /// `exact_pssz` answers as the rule does. A transaction with a place
    /// nobody knows inside it is the one input the exact reader refuses
    /// and the rule takes: L3 does not reach inside a packed value.
    /// The head of a status row is found where the packing puts it.
    #[test]
    fn the_head_of_a_packed_status_row() {
        use crate::{BlockInfo, StatusRow};
        let mut header = BlockHeader::default();
        header.blockNum = 35;
        header.previous = [7u8; 32].into();
        header.newConsensus = Some(Default::default());
        header.authCode = Some(Default::default());
        let id = super::block_id(&header);
        let mut row = StatusRow {
            debug: None,
            chainId: [3u8; 32].into(),
            current: header.clone(),
            head: Some(BlockInfo {
                header: header.clone(),
                blockId: id,
            }),
            consensus: Default::default(),
        };
        let packed = psio::to_pssz(&row);
        let (bytes, named) = super::packed_status_head(&packed).unwrap().expect("a head");
        assert_eq!(bytes, &psio::to_pssz(&header)[..]);
        assert_eq!(named, id);
        assert_eq!(super::packed_header_block_id(bytes).unwrap(), id);
        row.head = None;
        assert_eq!(
            super::packed_status_head(&psio::to_pssz(&row)).unwrap(),
            None
        );
        for cut in 0..packed.len() {
            let _ = super::packed_status_head(&packed[..cut]);
        }

        // P: the id is of the header's bytes as the row has them. A row
        // whose head's header has four more places, each holding
        // nothing, reads (with a reader that skips) as the
        // same header, and that header packed again has the id the row
        // gives; what the row holds is not a header's bytes.
        let plain = psio::to_pssz(&header);
        assert_eq!(
            u32::from_le_bytes(plain[..4].try_into().unwrap()),
            152 + 8,
            "two places after the fixed members"
        );
        let mut longer = (152u32 + 8 + 16).to_le_bytes().to_vec();
        longer.extend_from_slice(&plain[4..4 + 152]);
        for place in 0..2 {
            let at = 4 + 152 + 4 * place;
            longer.extend_from_slice(
                &(u32::from_le_bytes(plain[at..at + 4].try_into().unwrap()) + 16).to_le_bytes(),
            );
        }
        for _ in 0..4 {
            longer.extend_from_slice(&((plain.len() - 4 + 16) as u32).to_le_bytes());
        }
        longer.extend_from_slice(&plain[4 + 152 + 8..]);
        let at = |n: usize| u32::from_le_bytes(packed[n..n + 4].try_into().unwrap()) as usize;
        let (head, consensus) = (4 + at(4 + 36), 4 + at(4 + 40));
        let mut other = packed[..4 + 40].to_vec();
        other.extend_from_slice(&((consensus - 4 + 16) as u32).to_le_bytes());
        other.extend_from_slice(&packed[4 + 44..head + 4 + 36]);
        other.extend_from_slice(&longer);
        other.extend_from_slice(&packed[consensus..]);
        let read: StatusRow = psio::from_pssz(&other).expect("a reader that skips reads it");
        // A strict reader refuses the row, and the header alone, as the
        // exact one does: every reader that holds bytes to a type's
        // packing descends into the header inside the row. (So a delta
        // that brings this row is refused for the row's format before
        // its head's id is looked at: `state_deltas::apply`, 3a.)
        use psio::pssz::Pssz;
        assert!(psio::pssz::validate_strict::<Pssz, StatusRow>(&other).is_err());
        assert!(psio::pssz::decode_strict::<Pssz, StatusRow>(&other).is_err());
        assert!(super::exact_pssz::<StatusRow>(&other).is_err());
        assert!(psio::pssz::validate_strict::<Pssz, BlockHeader>(&longer).is_err());
        assert!(psio::pssz::decode_strict::<Pssz, BlockHeader>(&longer).is_err());
        assert!(
            psio::validate_pssz::<StatusRow>(&other).is_ok(),
            "the validator that is not strict takes it"
        );
        let read = read.head.expect("a head");
        assert_eq!(read.header, header);
        assert_eq!(
            super::block_id(&read.header),
            read.blockId,
            "packed again, the header has the id the row gives"
        );
        let (bytes, named) = super::packed_status_head(&other).unwrap().expect("a head");
        assert_eq!(bytes, &longer[..]);
        assert_eq!(named, id);
        assert!(
            super::packed_header_block_id(bytes).is_err(),
            "the bytes the row holds are no header's (L3), and have no id"
        );
    }

    #[test]
    fn the_exact_reader_and_packing_again_answer_the_same() {
        use crate::{Block, SignedBlock};
        use psio::pssz::{Pssz, PsszPack, PsszUnpack};
        // (inputs, taken by both, taken by the rule alone)
        type Counts = (usize, usize, usize);
        fn compare<T>(what: &str, bytes: &[u8], counts: &mut Counts)
        where
            T: PsszPack<Pssz> + PsszUnpack<Pssz> + PartialEq + std::fmt::Debug,
        {
            let rule = super::exact_by_packing_again::<T>(bytes);
            let reader = psio::pssz::decode_strict::<Pssz, T>(bytes);
            let ours = super::exact_pssz::<T>(bytes);
            counts.0 += 1;
            assert!(
                reader.is_err() || rule.is_ok(),
                "{what}: the exact reader took bytes that are not a packing"
            );
            assert_eq!(ours.is_ok(), rule.is_ok(), "{what}");
            if let (Ok(ours), Ok(rule)) = (&ours, &rule) {
                assert_eq!(ours, rule, "{what}");
                if reader.is_ok() {
                    counts.1 += 1
                } else {
                    counts.2 += 1
                }
            }
        }
        fn neighbours<T>(what: &str, bytes: &[u8], counts: &mut Counts)
        where
            T: PsszPack<Pssz> + PsszUnpack<Pssz> + PartialEq + std::fmt::Debug,
        {
            compare::<T>(what, bytes, counts);
            for at in 0..bytes.len() {
                for change in [1u8, 4, 0x80, 0xff] {
                    let mut other = bytes.to_vec();
                    other[at] ^= change;
                    compare::<T>(what, &other, counts);
                }
            }
            for cut in 0..bytes.len() {
                compare::<T>(what, &bytes[..cut], counts);
            }
            for tail in [&[0u8][..], &[1], &[0, 0, 0, 0], &[4, 0, 0, 0]] {
                let mut other = bytes.to_vec();
                other.extend_from_slice(tail);
                compare::<T>(what, &other, counts);
            }
        }
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/block-header-v2.json"
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut counts = (0, 0, 0);
        for form in file["refused"].as_array().unwrap() {
            neighbours::<BlockHeader>(
                "a refused header",
                &unhex(form["bytes"].as_str().unwrap()),
                &mut counts,
            );
        }
        for case in file["cases"]
            .as_array()
            .unwrap()
            .iter()
            .chain(file["deploymentCases"].as_array().unwrap())
        {
            let bytes = unhex(case["header"].as_str().unwrap());
            neighbours::<BlockHeader>("a header", &bytes, &mut counts);
            let header: BlockHeader = psio::from_pssz(&bytes).unwrap();
            let signed = psio::to_pssz(&SignedBlock {
                block: Block {
                    header,
                    proofs: Some(Vec::new()),
                    ..Default::default()
                },
                signature: vec![1],
                auxConsensusData: Some(vec![2]),
            });
            neighbours::<SignedBlock>("a signed block", &signed, &mut counts);
        }

        // A block with transactions, each with a claim and a proof.
        let transaction = |n: u32| crate::Transaction {
            tapos: Default::default(),
            actions: vec![crate::Action {
                sender: crate::AccountNumber::from(11u64),
                service: crate::AccountNumber::from(12u64),
                method: crate::MethodNumber::from("credit"),
                rawData: n.to_le_bytes().repeat(40).into(),
            }],
            claims: vec![crate::Claim {
                verifier: [13; 32].into(),
                rawData: vec![7; 33].into(),
            }],
        };
        let block_of = |transactions: Vec<psio::pssz::Nested<crate::Transaction>>| {
            let count = transactions.len();
            SignedBlock {
                block: Block {
                    header: BlockHeader::default(),
                    transactions,
                    subjectiveData: (0..count).map(|n| vec![vec![n as u8; 3]]).collect(),
                    proofs: Some((0..count).map(|_| vec![vec![9; 64]]).collect()),
                    failedEvents: Some(vec![1, 2, 3]),
                    ..Default::default()
                },
                signature: vec![5; 64],
                auxConsensusData: None,
            }
        };
        let packed = |n: u32| psio::pssz::Nested::new(&transaction(n)).unwrap();
        neighbours::<SignedBlock>(
            "a block with transactions",
            &psio::to_pssz(&block_of(vec![packed(0), packed(1)])),
            &mut counts,
        );
        assert_eq!(
            counts.2, 0,
            "no neighbour is taken by the rule and not by the exact reader"
        );
        assert!(counts.0 > 40_000 && counts.1 > 20, "{counts:?}");

        // A transaction with a place nobody knows inside it.
        #[derive(psio::PsszPack, psio::PsszUnpack)]
        struct TransactionOfLater {
            tapos: crate::Tapos,
            actions: Vec<crate::Action>,
            claims: Vec<crate::Claim>,
            later: Option<u32>,
        }
        let of_now = transaction(3);
        let of_later = psio::to_pssz(&TransactionOfLater {
            tapos: of_now.tapos.clone(),
            actions: of_now.actions.clone(),
            claims: of_now.claims.clone(),
            later: Some(7),
        });
        assert_ne!(of_later, psio::to_pssz(&of_now));
        let block = psio::to_pssz(&block_of(vec![
            packed(0),
            psio::pssz::Nested::unchecked(of_later.clone()),
        ]));
        assert!(psio::pssz::decode_strict::<Pssz, SignedBlock>(&block).is_err());
        let read: SignedBlock =
            crate::exact_pssz(&block).expect("L3 does not reach inside a transaction");
        assert_eq!(read.block.transactions[1].bytes(), of_later);
        let mut inside = (0, 0, 0);
        compare::<SignedBlock>("a transaction of later", &block, &mut inside);
        assert_eq!(inside, (1, 0, 1));
    }

    /// What the exact reader costs against read, pack and compare. Printed:
    /// `cargo test --release -p psibase the_cost_of_the_exact_reader -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_cost_of_the_exact_reader() {
        use crate::{Block, SignedBlock};
        let transaction = |n: u32| {
            psio::pssz::Nested::new(&crate::Transaction {
                tapos: Default::default(),
                actions: vec![crate::Action {
                    sender: crate::AccountNumber::from(11u64),
                    service: crate::AccountNumber::from(12u64),
                    method: crate::MethodNumber::from("credit"),
                    rawData: n.to_le_bytes().repeat(40).into(),
                }],
                claims: vec![crate::Claim {
                    verifier: [13; 32].into(),
                    rawData: vec![7; 33].into(),
                }],
            })
            .unwrap()
        };
        let big = psio::to_pssz(&SignedBlock {
            block: Block {
                transactions: (0..1000).map(transaction).collect(),
                subjectiveData: (0..1000).map(|n| vec![vec![n as u8; 3]]).collect(),
                proofs: Some((0..1000).map(|_| vec![vec![9; 64]]).collect()),
                ..Default::default()
            },
            signature: vec![5; 64],
            auxConsensusData: None,
        });
        let best = |f: &dyn Fn()| {
            (0..300)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1e6
                })
                .fold(f64::MAX, f64::min)
        };
        println!(
            "a signed block of 1,000 transactions, {} bytes: read {:.0} us; read, pack, compare {:.0} us; exact_pssz {:.0} us; psio validate_strict alone {:.0} us",
            big.len(),
            best(&|| { std::hint::black_box(psio::from_pssz::<SignedBlock>(&big).unwrap()); }),
            best(&|| { std::hint::black_box(super::exact_by_packing_again::<SignedBlock>(&big).unwrap()); }),
            best(&|| { std::hint::black_box(crate::exact_pssz::<SignedBlock>(&big).unwrap()); }),
            best(&|| { psio::pssz::validate_strict::<psio::pssz::Pssz, SignedBlock>(&big).unwrap(); }),
        );
    }
}
