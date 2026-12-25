//! Claims: what a key signs, the code that checks a claim, and the budget
//! for a transaction's proofs (`doc/consensus/claims.md`;
//! gofractally/psibase#3275).
//!
//! The rules of that document as functions of their arguments alone: none
//! reads state. A node, a service and a signer all take them from here, and
//! `rust/psibase/tests/claims_vectors.rs` holds them to the vector files
//! both nodes read.

use crate::{sha256, Checksum256, Seconds, Tapos, TimePointSec};

/// What begins the bytes a key signs for a transaction. ASCII, no
/// terminator: 22 bytes.
pub const TRANSACTION_TAG: &str = "psibase:transaction:v1";

/// What stands in place of a block's id for a transaction that names no
/// block: a sign-in, which is never put in a block. No block has this id.
pub const NO_BLOCK_ID: Checksum256 = [0; 32];

/// What a signer says in place of signing for one block under a header
/// that names another ([`SigningHead::bytes_to_sign`]).
pub const NOT_THE_HEADS_BLOCK: &str =
    "the transaction's header does not name the block it would be signed for";

/// What a node refuses a transaction with whose `refBlockIndex` names a
/// slot of the record of recent blocks that was never written. The same
/// text in both nodes.
pub const NAMES_NO_BLOCK: &str = "the transaction names a block this chain does not hold";

/// The bytes whose SHA-256 is [`signed_hash`]: the tag, the whole id of
/// the block the transaction names, the transaction's id. 86 bytes.
pub fn signed_hash_preimage(block_id: &Checksum256, transaction_id: &Checksum256) -> [u8; 86] {
    let mut bytes = [0u8; 86];
    bytes[..22].copy_from_slice(TRANSACTION_TAG.as_bytes());
    bytes[22..54].copy_from_slice(block_id);
    bytes[54..].copy_from_slice(transaction_id);
    bytes
}

/// What a key signs for a transaction, and what the code that checks a
/// claim is handed: `SHA-256( tag | block id | transaction id )`.
///
/// The transaction's id is the SHA-256 of its packed bytes and does not
/// depend on the block; this does, so a signature made for one block
/// verifies on no chain without that block.
pub fn signed_hash(block_id: &Checksum256, transaction_id: &Checksum256) -> Checksum256 {
    sha256(&signed_hash_preimage(block_id, transaction_id))
}

/// The number of a chain's first block.
pub const FIRST_BLOCK: u32 = 2;

/// The slots of the record of recent blocks that are written when block
/// `block_num` becomes the head: its low 7 bits, and for a multiple of
/// 8,192 also the slot of the old blocks. No block has the number 0: the
/// chain's first block is written to that slot (128) in its place, so that
/// a young chain has an old block to name.
pub fn recent_block_slots(block_num: u32) -> (u8, Option<u8>) {
    let recent = (block_num & 0x7f) as u8;
    let old = if block_num == FIRST_BLOCK {
        Some(0x80)
    } else {
        (block_num & 0x1fff == 0).then(|| (((block_num >> 13) & 0x7f) as u8) | 0x80)
    };
    (recent, old)
}

/// The block a transaction names with `ref_block_index` when the head is
/// `head`, or `None` where the slot was never written.
///
/// Under 128: the newest block whose number has those low 7 bits. 128 or
/// more: the newest multiple of 8,192 whose number / 8,192 has those low 7
/// bits, the chain's first block standing for the multiple 0.
pub fn named_block(head: u32, ref_block_index: u8) -> Option<u32> {
    if ref_block_index < 0x80 {
        let back = head.wrapping_sub(ref_block_index as u32) & 0x7f;
        let n = head.checked_sub(back)?;
        (n >= FIRST_BLOCK).then_some(n)
    } else {
        let k = (ref_block_index & 0x7f) as u32;
        let m = head >> 13;
        let back = m.wrapping_sub(k) & 0x7f;
        match m.checked_sub(back)? {
            0 => (head >= FIRST_BLOCK).then_some(FIRST_BLOCK),
            q => Some(q << 13),
        }
    }
}

/// The id of verify code: the first 8 bytes of the hash of its code.
pub type CodeId = [u8; 8];

/// The id of the code whose hash is `code_hash`.
pub fn code_id(code_hash: &Checksum256) -> CodeId {
    let mut id = [0u8; 8];
    id.copy_from_slice(&code_hash[..8]);
    id
}

/// Why code may not be stored under its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeIdRefusal {
    /// The id is 8 zero bytes, which in a claim mean "no code".
    Zero,
    /// The id is bound to other code, for good.
    Taken,
}

impl std::fmt::Display for CodeIdRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CodeIdRefusal::Zero => "the code's id is zero, which names no code",
            CodeIdRefusal::Taken => "the code's id is bound to other code",
        })
    }
}

/// May code with the hash `code_hash` be stored, when its id is bound to
/// `bound` (`None`: not bound yet)? Where it may, the id is bound to
/// `code_hash` afterwards, and stays so when the code's bytes are removed.
pub fn bind_code_id(
    bound: Option<&Checksum256>,
    code_hash: &Checksum256,
) -> Result<(), CodeIdRefusal> {
    if code_id(code_hash) == [0u8; 8] {
        return Err(CodeIdRefusal::Zero);
    }
    match bound {
        Some(hash) if hash != code_hash => Err(CodeIdRefusal::Taken),
        _ => Ok(()),
    }
}

/// Why bytes are not code as a chain stores it: one complete Brotli stream
/// (RFC 7932) and nothing else (`doc/consensus/claims.md`, section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCode {
    /// Not one complete stream: it is damaged, it ends early, or it asks
    /// for the "large window" extension.
    NotAStream,
    /// Bytes follow the end of the stream.
    BytesAfterTheEnd,
    /// It inflates to more than the limit it was read with.
    TooLarge,
}

impl core::fmt::Display for NotCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            NotCode::NotAStream => "the code is not one complete Brotli stream",
            NotCode::BytesAfterTheEnd => "bytes follow the end of the code's Brotli stream",
            NotCode::TooLarge => "the code inflates to more than the limit",
        })
    }
}

impl std::error::Error for NotCode {}

/// Inflates `code`, handing what comes out to `take` piece by piece, and
/// gives the number of bytes that came out. No more than `limit` bytes are
/// ever made: a stream that holds more is refused as soon as it is known
/// to. The one inflater of code in Rust: a node's compiler, the checker of
/// a code claim and a tool all read code with it, so that they agree on
/// what is code.
fn inflate_code_with(
    code: &[u8],
    limit: u64,
    mut take: impl FnMut(&[u8]),
) -> Result<u64, NotCode> {
    use brotli::{BrotliDecompressStream, BrotliResult, BrotliState};
    let alloc = brotli::enc::StandardAlloc::default;
    let mut state = BrotliState::new(alloc(), alloc(), alloc());
    // This decoder takes the "large window" extension unless told not to;
    // the extension is not RFC 7932 and such a stream is not code.
    state.large_window = false;
    let mut piece = vec![0u8; 32 * 1024];
    let (mut left_in, mut at_in, mut total, mut made) = (code.len(), 0usize, 0usize, 0u64);
    loop {
        let (mut left_out, mut at_out) = (piece.len(), 0usize);
        let result = BrotliDecompressStream(
            &mut left_in,
            &mut at_in,
            code,
            &mut left_out,
            &mut at_out,
            &mut piece,
            &mut total,
            &mut state,
        );
        made += at_out as u64;
        if made > limit {
            return Err(NotCode::TooLarge);
        }
        take(&piece[..at_out]);
        match result {
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::ResultSuccess if left_in == 0 => return Ok(made),
            BrotliResult::ResultSuccess => return Err(NotCode::BytesAfterTheEnd),
            // All of the input was given: a stream that wants more ends early
            BrotliResult::NeedsMoreInput | BrotliResult::ResultFailure => {
                return Err(NotCode::NotAStream)
            }
        }
    }
}

/// The module `code` holds: its Brotli stream inflated, at most `limit`
/// bytes.
pub fn inflate_code(code: &[u8], limit: u64) -> Result<Vec<u8>, NotCode> {
    let mut module = Vec::new();
    inflate_code_with(code, limit, |piece| module.extend_from_slice(piece))?;
    Ok(module)
}

/// The size of the module `code` holds, without keeping it: at most
/// `limit`.
pub fn inflated_size(code: &[u8], limit: u64) -> Result<u64, NotCode> {
    inflate_code_with(code, limit, |_| {})
}

/// PROVISIONAL: the most a module may inflate to unless the chain has set
/// another limit.
pub const MAX_INFLATED_CODE: u32 = 16 * 1024 * 1024;

/// The data of the claim that states what code inflates to (section 5 of
/// `doc/consensus/claims.md`; gofractally/psibase#2480). Its proof is
/// empty; its checker is the standard checker `verify-brotli`.
///
/// It says: in this transaction there is an action whose data holds, from
/// `offset` on, `size` bytes whose SHA-256 is `codeHash`, and those bytes
/// are one Brotli stream that inflates to exactly `inflatedSize` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_snake_case)]
pub struct CodeSize {
    /// SHA-256 of the compressed bytes: the hash the code is known by.
    pub codeHash: Checksum256,
    pub inflatedSize: u32,
    /// Where the bytes begin in the data of the action that holds them.
    pub offset: u32,
    /// How many bytes: the compressed code, whole.
    pub size: u32,
}

/// Why a claim of [`CodeSize`] does not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeSizeRefusal {
    /// The claim's data is not the 44 bytes.
    NotTheClaim,
    /// The proof is not empty.
    ProofNotEmpty,
    /// The claim is of no transaction, or its bytes are not one.
    NoTransaction,
    /// No action's data holds bytes with that hash at that place.
    NotInTheTransaction,
    /// The bytes are there and are not code.
    NotCode(NotCode),
    /// They inflate to another size than stated.
    OtherSize,
}

impl core::fmt::Display for CodeSizeRefusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            CodeSizeRefusal::NotTheClaim => f.write_str("the claim's data is not 44 bytes"),
            CodeSizeRefusal::ProofNotEmpty => f.write_str("a claim about code has no proof"),
            CodeSizeRefusal::NoTransaction => f.write_str("the claim is of no transaction"),
            CodeSizeRefusal::NotInTheTransaction => {
                f.write_str("no action holds bytes with the claim's hash at its place")
            }
            CodeSizeRefusal::NotCode(why) => why.fmt(f),
            CodeSizeRefusal::OtherSize => {
                f.write_str("the code does not inflate to the size the claim states")
            }
        }
    }
}

impl std::error::Error for CodeSizeRefusal {}

impl CodeSize {
    /// The size of the claim's data.
    pub const BYTES: usize = 44;

    /// Where the code begins in the data of a `setCode` it is given to
    /// directly: after the size of the fixed part (4), the account (8),
    /// `vmType`, `vmVersion` and the code's offset (4).
    pub const OFFSET_IN_SET_CODE: u32 = 18;

    /// The claim's data: the hash, then the three numbers, least
    /// significant byte first.
    pub fn to_bytes(&self) -> [u8; Self::BYTES] {
        let mut bytes = [0u8; Self::BYTES];
        bytes[..32].copy_from_slice(&self.codeHash);
        bytes[32..36].copy_from_slice(&self.inflatedSize.to_le_bytes());
        bytes[36..40].copy_from_slice(&self.offset.to_le_bytes());
        bytes[40..].copy_from_slice(&self.size.to_le_bytes());
        bytes
    }

    /// The claim that data is, where it is the 44 bytes.
    pub fn from_bytes(data: &[u8]) -> Option<CodeSize> {
        let n = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
        (data.len() == Self::BYTES).then_some(())?;
        Some(CodeSize {
            codeHash: data[..32].try_into().ok()?,
            inflatedSize: n(32)?,
            offset: n(36)?,
            size: n(40)?,
        })
    }

    /// The claim for `code` where it sits in `action_data` (the first
    /// place it is found), stating that it inflates to `inflated_size`.
    /// `None` where the data does not hold the code. For a signer, which
    /// has the module and so knows the size without inflating.
    pub fn of(action_data: &[u8], code: &[u8], inflated_size: u32) -> Option<CodeSize> {
        let offset = match code.len() {
            0 => 0,
            n => action_data.windows(n).position(|window| window == code)?,
        };
        Some(CodeSize {
            codeHash: sha256(code),
            inflatedSize: inflated_size,
            offset: offset.try_into().ok()?,
            size: code.len().try_into().ok()?,
        })
    }

    /// THE CHECKER'S WHOLE RULE: does the claim with the data `claim` and
    /// the proof `proof` hold for the packed `transaction` it is a claim
    /// of (`None`: it is of none, as a claim of a block's header is)?
    ///
    /// The actions are tried in order; the first whose data holds bytes
    /// with the hash at the place decides, since bytes with one hash are
    /// the same bytes wherever they are.
    pub fn holds(
        claim: &[u8],
        proof: &[u8],
        transaction: Option<&[u8]>,
    ) -> Result<(), CodeSizeRefusal> {
        let stated = CodeSize::from_bytes(claim).ok_or(CodeSizeRefusal::NotTheClaim)?;
        if !proof.is_empty() {
            return Err(CodeSizeRefusal::ProofNotEmpty);
        }
        let transaction = transaction
            .and_then(|packed| psio::from_pssz::<crate::Transaction>(packed).ok())
            .ok_or(CodeSizeRefusal::NoTransaction)?;
        let (from, to) = (stated.offset as usize, stated.offset as u64 + stated.size as u64);
        let code = transaction
            .actions
            .iter()
            .filter_map(|action| action.rawData.get(from..usize::try_from(to).ok()?))
            .find(|bytes| sha256(bytes) == stated.codeHash)
            .ok_or(CodeSizeRefusal::NotInTheTransaction)?;
        match inflated_size(code, stated.inflatedSize as u64) {
            Ok(size) if size == stated.inflatedSize as u64 => Ok(()),
            Ok(_) | Err(NotCode::TooLarge) => Err(CodeSizeRefusal::OtherSize),
            Err(why) => Err(CodeSizeRefusal::NotCode(why)),
        }
    }
}

/// The budget for a transaction's proofs: the 16 bits of the header's
/// `claimBudget` and the chain's limit.
pub mod claim_gas {
    /// The value of the pattern `0xffff`: the whole limit.
    pub const TOP: u64 = 1_048_512;

    /// No block a transaction may name is this far behind the head.
    pub const REACH: u32 = 1 << 20;

    /// PROVISIONAL, until the engines are measured: the pair a chain boots
    /// with. A signer does not use these: it reads the pair in force from
    /// the node ([`crate::SigningHead`]).
    pub const DEFAULT_LIMIT: u64 = 4_294_967_296;
    pub const DEFAULT_SETUP: u64 = 100_000;
    pub const DEFAULT_PAIR: Pair = Pair { limit: DEFAULT_LIMIT, setup: DEFAULT_SETUP };

    /// PROVISIONAL, until the engines are measured: what the check of one
    /// signature may use beyond its setup, for every standard checker.
    pub const SIGNATURE_CHECK: u64 = 50_000_000;

    /// The pattern a signer states for a transaction whose claims' runs
    /// need `needs` beyond their setups: the smallest that covers every
    /// setup and every need. `None` where the chain's whole limit does not.
    pub fn budget(pair: Pair, needs: &[u64]) -> Option<u16> {
        if needs.is_empty() {
            return Some(0);
        }
        let mut total = needs.len() as u128 * pair.setup as u128;
        for &need in needs {
            total += need as u128;
        }
        smallest(pair.limit, u64::try_from(total).ok()?)
    }

    /// The share a pattern stands for, of [`TOP`]: 3 bits of exponent, 13
    /// of mantissa. Every pattern is valid, and a larger pattern is a
    /// larger value.
    pub fn value(pattern: u16) -> u64 {
        let e = (pattern >> 13) as u32;
        let m = (pattern & 0x1fff) as u64;
        if e == 0 {
            m
        } else {
            (8192 + m) << (e - 1)
        }
    }

    /// The gas a pattern states under the limit `limit`, rounded down.
    pub fn gas(limit: u64, pattern: u16) -> u64 {
        (limit as u128 * value(pattern) as u128 / TOP as u128) as u64
    }

    /// The smallest pattern whose gas under `limit` is at least `needed`,
    /// or `None` where the whole limit is not enough.
    pub fn smallest(limit: u64, needed: u64) -> Option<u16> {
        if gas(limit, 0xffff) < needed {
            return None;
        }
        let (mut lo, mut hi) = (0u16, 0xffffu16);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if gas(limit, mid) >= needed {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        Some(lo)
    }

    /// The chain's limit for one transaction's proofs and its charge for
    /// making one instance of verify code ready.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Pair {
        pub limit: u64,
        pub setup: u64,
    }

    /// What a node keeps of the pair: the one in force, the one before it,
    /// and the number of the block in which it changed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Record {
        pub current: Pair,
        pub previous: Pair,
        pub change_block: u32,
    }

    /// The pair a transaction is held to: the one in force at the block it
    /// names, which is the one its signer read. A transaction that names no
    /// block is held to the current pair.
    pub fn in_force(record: &Record, named_block: Option<u32>) -> Pair {
        match named_block {
            Some(n) if n < record.change_block => record.previous,
            _ => record.current,
        }
    }

    /// May the pair change in block `block`? Only if it never changed, or
    /// the last change is so far back that no transaction can name a block
    /// before it.
    pub fn may_change(record: &Record, block: u32) -> bool {
        record.current == record.previous
            || block.checked_sub(record.change_block).is_some_and(|d| d >= REACH)
    }

    /// The record after the pair changes to `to` in block `block`.
    pub fn changed(record: &Record, block: u32, to: Pair) -> Record {
        Record { current: to, previous: record.current, change_block: block }
    }

    /// Why a transaction's proofs are not within its budget.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Refusal {
        /// It has no claim and states a budget other than 0.
        NoClaim,
        /// The budget does not cover the setup of its claims.
        UnderSetup,
        /// One claim's run used more than the budget leaves.
        RunOver,
        /// The runs together used more than the budget leaves.
        TogetherOver,
    }

    impl std::fmt::Display for Refusal {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(match self {
                Refusal::NoClaim => "a transaction with no claim states the budget 0",
                Refusal::UnderSetup => "the budget is under the setup of its claims",
                Refusal::RunOver => "a run is over the budget",
                Refusal::TogetherOver => "the runs together are over the budget",
            })
        }
    }

    /// What one claim's run may use at most beyond its setup, in a
    /// transaction of `claims` claims that states `pattern`: the budget less
    /// every claim's setup. The runs together may use no more than this
    /// either, so a node may give each run this much and add up afterwards.
    pub fn run_limit(pair: Pair, pattern: u16, claims: usize) -> Result<u64, Refusal> {
        let stated = gas(pair.limit, pattern);
        if claims == 0 {
            return if pattern == 0 { Ok(0) } else { Err(Refusal::NoClaim) };
        }
        let setups = claims as u128 * pair.setup as u128;
        if setups > stated as u128 {
            return Err(Refusal::UnderSetup);
        }
        Ok(stated - setups as u64)
    }

    /// Whether a transaction's proofs are within its budget, given what
    /// each claim's run used beyond its setup. Accepted: the gas the sender
    /// is billed, which is all the transaction stated.
    pub fn settle(pair: Pair, pattern: u16, used: &[u64]) -> Result<u64, Refusal> {
        let limit = run_limit(pair, pattern, used.len())?;
        if used.iter().any(|&u| u > limit) {
            return Err(Refusal::RunOver);
        }
        if used.iter().map(|&u| u as u128).sum::<u128>() > limit as u128 {
            return Err(Refusal::TogetherOver);
        }
        Ok(gas(pair.limit, pattern))
    }
}

/// What a signer reads from the node just before it signs
/// (`GET /common/tapos/head`, packed): the block to name, with its whole
/// id, the head's time, and the pair the budget is counted in. All of one
/// answer, so they are of one state.
///
/// Not consensus: no node keeps it and it may gain members.
#[derive(
    Debug,
    Clone,
    Copy,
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
#[allow(non_snake_case)]
pub struct SigningHead {
    pub headNum: u32,
    /// The head's time, in whole seconds: an expiration or a sequence is
    /// counted from it, never from this computer's clock.
    pub headTime: TimePointSec,
    /// The block to name: the newest final block while the chain's record
    /// of recent blocks still holds it, otherwise the head.
    pub refBlockIndex: u8,
    pub refBlockNum: u32,
    pub refBlockId: Checksum256,
    /// Whether the named block is final. A signature for a block that is
    /// not final is no signature on a fork without that block.
    pub isFinal: bool,
    /// The pair in force for a transaction that names that block.
    pub claimGasLimit: u64,
    pub claimGasSetup: u64,
}

/// Why the bytes a node answered with give no head to sign for
/// ([`SigningHead::of_packed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_snake_case)]
pub enum NoSigningHead {
    /// The bytes are not the packed record: too few, too many, or not its
    /// form.
    NotTheRecord { len: usize },
    /// The record does not name the block it says it names
    /// ([`SigningHead::names_its_block`]).
    NamesAnotherBlock {
        headNum: u32,
        refBlockIndex: u8,
        refBlockNum: u32,
    },
}

impl core::fmt::Display for NoSigningHead {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NoSigningHead::NotTheRecord { len } => {
                write!(f, "its {len} bytes are not the record")
            }
            NoSigningHead::NamesAnotherBlock { headNum, refBlockIndex, refBlockNum } => write!(
                f,
                "with head {headNum} its index {refBlockIndex} does not name block \
                 {refBlockNum}, or the id is not that block's"
            ),
        }
    }
}

impl std::error::Error for NoSigningHead {}

impl SigningHead {
    /// The head the body of a node's answer to `GET /common/tapos/head`
    /// gives, or why it gives none. The one reader of those bytes, for a
    /// tool, a plugin and a page's wasm alike: the whole body is the
    /// record and nothing else, and the record names the block it says it
    /// names. Nothing is signed for bytes this refuses, and nothing is
    /// assumed in their place.
    pub fn of_packed(body: &[u8]) -> Result<SigningHead, NoSigningHead> {
        let head = psio::from_pssz::<SigningHead>(body)
            .map_err(|_| NoSigningHead::NotTheRecord { len: body.len() })?;
        if !head.names_its_block() {
            return Err(NoSigningHead::NamesAnotherBlock {
                headNum: head.headNum,
                refBlockIndex: head.refBlockIndex,
                refBlockNum: head.refBlockNum,
            });
        }
        Ok(head)
    }

    /// The head that names the head block itself, not known to be final.
    /// What a tester and a tool that holds the chain's state use.
    pub fn of_block(
        block_num: u32,
        id: &Checksum256,
        time: TimePointSec,
        pair: claim_gas::Pair,
    ) -> Self {
        SigningHead {
            headNum: block_num,
            headTime: time,
            refBlockIndex: recent_block_slots(block_num).0,
            refBlockNum: block_num,
            refBlockId: *id,
            isFinal: false,
            claimGasLimit: pair.limit,
            claimGasSetup: pair.setup,
        }
    }

    /// The head a node answers a signer with, from what it holds: the
    /// head's number, id and time, the number of the newest final block
    /// (the head's `commitNum`), and its record of recent blocks
    /// (`id_at(slot)`: the id in that slot, or nothing).
    ///
    /// It names the newest final block while the record still holds it
    /// (the head is less than 128 blocks past it), otherwise the head
    /// itself, final only if the head is the final block.
    pub fn of_chain(
        head_num: u32,
        head_id: &Checksum256,
        head_time: TimePointSec,
        final_num: u32,
        pair: claim_gas::Pair,
        id_at: impl FnOnce(u8) -> Option<Checksum256>,
    ) -> Self {
        let mut result = SigningHead {
            isFinal: final_num == head_num,
            ..Self::of_block(head_num, head_id, head_time, pair)
        };
        if final_num >= FIRST_BLOCK && final_num < head_num && head_num - final_num < 128 {
            let slot = recent_block_slots(final_num).0;
            if let Some(id) = id_at(slot) {
                result.refBlockIndex = slot;
                result.refBlockNum = final_num;
                result.refBlockId = id;
                result.isFinal = true;
            }
        }
        result
    }

    pub fn pair(&self) -> claim_gas::Pair {
        claim_gas::Pair { limit: self.claimGasLimit, setup: self.claimGasSetup }
    }

    /// The header of a HASH-MODE transaction signed now ([`Tapos::hash`]):
    /// it expires [`Tapos::HASH_SIGN_AHEAD_SECONDS`] after this head's
    /// time. The default for software that signs and sends at once.
    pub fn hash_tapos(&self) -> Tapos {
        Tapos::hash(self.headTime, self.refBlockIndex)
    }

    /// [`hash_tapos`](Self::hash_tapos) with a shorter life: `seconds`
    /// after this head's time.
    pub fn hash_tapos_expiring(&self, seconds: i64) -> Tapos {
        Tapos { expiration: self.headTime + Seconds::from_ticks(seconds), ..self.hash_tapos() }
    }

    /// The pattern for a transaction with `signatures` claims, each the
    /// check of one signature by a standard checker.
    pub fn signature_budget(&self, signatures: usize) -> Option<u16> {
        claim_gas::budget(self.pair(), &vec![claim_gas::SIGNATURE_CHECK; signatures])
    }

    /// What a key signs for the transaction of `transaction_id` that names
    /// this head's block.
    pub fn signed_hash(&self, transaction_id: &Checksum256) -> Checksum256 {
        signed_hash(&self.refBlockId, transaction_id)
    }

    /// Whether this head names what it says it names: its index names its
    /// block under its own head, and that block's id begins with the
    /// block's number (as every id does). A signer signs for no head that
    /// does not ([`of_packed`](Self::of_packed) refuses one).
    pub fn names_its_block(&self) -> bool {
        named_block(self.headNum, self.refBlockIndex) == Some(self.refBlockNum)
            && self.refBlockId[..4] == self.refBlockNum.to_be_bytes()
    }

    /// The 86 bytes a signer that hashes what it is given (every
    /// `Signer` of this library does, with SHA-256) is given for the
    /// packed transaction, so that what it signs is
    /// [`signed_hash`](Self::signed_hash). For a program that puts a
    /// transaction together by itself.
    ///
    /// `None` where the packed transaction's header does not name this
    /// head's block ([`NOT_THE_HEADS_BLOCK`]): a signature for one block
    /// under a header that names another is refused by every node, so it
    /// is not made.
    pub fn bytes_to_sign(&self, packed_transaction: &[u8]) -> Option<[u8; 86]> {
        // A packed transaction begins with the size of its fixed part
        // (`15000000`) and its header, whose 11th byte is the index.
        let names_it = packed_transaction.get(..4) == Some(&[0x15, 0, 0, 0][..])
            && packed_transaction.get(14) == Some(&self.refBlockIndex);
        names_it.then(|| signed_hash_preimage(&self.refBlockId, &sha256(packed_transaction)))
    }

    /// [`hash_tapos`](Self::hash_tapos) with the budget stated for
    /// `claims` claims, each the check of one signature or of a proof that
    /// needs no more. `None` where the chain's limit does not cover them.
    pub fn hash_tapos_for(&self, claims: usize) -> Option<Tapos> {
        Some(Tapos { claimBudget: self.signature_budget(claims)?, ..self.hash_tapos() })
    }
}
