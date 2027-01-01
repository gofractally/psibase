//! Claims: what a key signs, the code that checks a claim, and the budget
//! for a transaction's proofs (`doc/consensus/claims.md`;
//! gofractally/psibase#3275).
//!
//! The rules of that document as functions of their arguments alone: none
//! reads state. A node, a service and a signer all take them from here, and
//! `rust/psibase/tests/claims_vectors.rs` holds them to the vector files
//! both nodes read.

use crate::{sha256, Checksum256, Seconds, Tapos, TimePointSec, Transaction};

/// What begins the bytes a key signs for a transaction. ASCII, no
/// terminator: 22 bytes.
pub const TRANSACTION_TAG: &str = "psibase:transaction:v1";

/// What stands in place of a block's id for a transaction that names no
/// block: a sign-in, which is never put in a block. No block has this id.
pub const NO_BLOCK_ID: Checksum256 = Checksum256([0; 32]);

/// What a signer says in place of signing for one block under a header
/// that names another ([`SigningHead::bytes_to_sign`]).
pub const NOT_THE_HEADS_BLOCK: &str =
    "the transaction's header does not name the block it would be signed for";

/// What a signer says where the chain's limit for a transaction's proofs
/// does not cover the checks of `claims` signatures
/// ([`SigningHead::signature_budget`] gives none). Such a transaction is
/// not made: it is never signed with a budget of 0 in the place of the one
/// it needs. The one sentence of every signer in Rust.
pub fn limit_does_not_cover(claims: usize) -> String {
    match claims {
        1 => "the chain's limit for proofs does not cover one signature".to_string(),
        claims => format!("the chain's limit for proofs does not cover {claims} signatures"),
    }
}

/// What a node refuses a transaction with whose `refBlockIndex` names a
/// slot of the record of recent blocks that was never written. The same
/// text in both nodes.
pub const NAMES_NO_BLOCK: &str = "the transaction names a block this chain does not hold";

/// The bytes whose SHA-256 is [`signed_hash`]: the tag, the whole id of
/// the block the transaction names, the transaction's id. 86 bytes.
pub fn signed_hash_preimage(block_id: &Checksum256, transaction_id: &Checksum256) -> [u8; 86] {
    let mut bytes = [0u8; 86];
    bytes[..22].copy_from_slice(TRANSACTION_TAG.as_bytes());
    bytes[22..54].copy_from_slice(&block_id[..]);
    bytes[54..].copy_from_slice(&transaction_id[..]);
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

/// The claim for the key `key` (the DER bytes of its
/// SubjectPublicKeyInfo), to be checked by the code whose hash is
/// `checker`: all 32 bytes of the hash of that code as it is stored
/// (doc/consensus/claims-build.md, H.2). Whoever forms a claim read the
/// hash on the chain: a signer from the node's list of checkers
/// (`psibase::ClaimHashes`; 3.4), a producer's from the consensus record's
/// list (5.5). 32 zero bytes form the claim that names no code.
pub fn key_claim(checker: &Checksum256, key: &[u8]) -> crate::Claim {
    crate::Claim {
        verifier: *checker,
        rawData: key.to_vec(),
    }
}

// What stored code is (one Brotli stream, read by one decoder, held to the
// size stated for it) is the crate `psibase_code`: the C++ node links the
// same code through `psibase_code_c`, so that both nodes give one answer
// for every stream (`doc/consensus/claims.md`, section 5).
pub use psibase_code::{
    code_compressor, code_not_compressed, compress_code, compress_code_quick, inflate_code,
    inflated_size, stored_module, NotCode, MAX_INFLATED_CODE,
};

/// The budget for a transaction's proofs: the 16 bits of the header's
/// `claimBudget` and the chain's limit.
pub mod claim_gas {
    /// The value of the pattern `0xffff`: the whole limit.
    pub const TOP: u64 = 1_048_512;

    /// No block a transaction may name is this far behind the head.
    pub const REACH: u32 = 1 << 20;

    /// PROVISIONAL DEFAULTS FROM MEASUREMENT ON TWO HOSTS
    /// (doc/consensus/claims-build.md, 4.1, "The numbers"): the pair of a
    /// chain that has not written one of its own. A chain changes it by
    /// writing native table 32 ([`crate::ClaimGasRow`]). A signer does not
    /// use these: it reads the pair in force from the node
    /// ([`crate::SigningHead`]).
    ///
    /// The limit holds 3 checks of a BLS signature, 25 by verify-384, 114
    /// by verify-r1 or 226 by verify-k1 as a signer states them
    /// ([`crate::check_need`]), each with its setup. SINCE THE OPERATORS OF
    /// A CLAIM'S CODE ARE WEIGHED IT IS A BOUND IN TIME: no code that was
    /// thought of takes more than a nanosecond of one core for a unit, so
    /// one transaction's proofs take about 4.3 s at the worst. To hold ten
    /// checks of a BLS signature, as it did while every operator counted
    /// 1, it would have to be 2.63 times larger, with a worst case of 11 s
    /// or more: a chain that wants that writes its own pair. The setup was
    /// set, before the weights, to what making an instance of the
    /// costliest of three verifiers, starting it and ending it took, in
    /// the units a run counted then; it stays, because at a nanosecond a
    /// unit nothing is under-charged by it. A quarter of it is what a run
    /// pays for each 64 KiB page of memory its instances hold ([`page`]).
    pub const DEFAULT_LIMIT: u64 = 4_294_967_296;
    pub const DEFAULT_SETUP: u64 = 1_000_000;
    pub const DEFAULT_PAIR: Pair = Pair {
        limit: DEFAULT_LIMIT,
        setup: DEFAULT_SETUP,
    };

    /// GOING: ONE FIGURE FOR EVERY CHECK, which is what a signer states
    /// that counts its claims ([`crate::SigningHead::signature_budget`])
    /// and has not moved to what the checks of its keys need
    /// ([`crate::SigningHead::key_signature_budget`]). Under the default
    /// pair it covers the check of a K1 signature by verify-k1 (a need of
    /// 18,000,000) or of an R1 one by verify-r1 (36,500,000). IT DOES NOT
    /// COVER the check of a P-384 signature (167,000,000) or of a BLS one
    /// (1,127,500,000): a transaction whose
    /// one claim is such a check uses more than the budget it states, and
    /// a node that holds transactions to their budgets refuses it; among
    /// more claims it is taken only where the others leave it room.
    /// Whether it covers a check that is not measured (one by verify-br1,
    /// one of a claim that is for no key) is not known. Who still states
    /// it, and the types of key each of them can sign with:
    /// doc/consensus/claims-build.md, 3.4, "Signers that state their
    /// budget by a count of claims". The signers of this library
    /// (`sign_transaction`, `sign_login`) do not use it. (The library's
    /// test `the_one_figure_by_count_holds_a_k1_and_an_r1_check_and_no_
    /// p384_or_bls_one` holds these words to the runs measured.)
    pub const SIGNATURE_CHECK: u64 = 50_000_000;

    /// PROVISIONAL, AND SET AGAIN AFTER THE WEIGHTS OF A RUN'S COUNT CHANGE:
    /// the processor time one unit of a transaction's STATED proof gas is
    /// billed as, in picoseconds, on a chain that has not set a rate of
    /// its own (the billing service's action `cpu_proof_rate`). It is the
    /// price recommended, not one that is settled, and it may change. 80
    /// picoseconds is what a unit took in the costliest standard checker
    /// on the slower of the two measured hosts BEFORE THE WEIGHTS
    /// (doc/consensus/claims-build.md, 4.1, "The numbers": 0.080 ns).
    /// Under the weights the same unit measured 0.058 ns there: the figure
    /// is not moved, and is the owner's to set again.
    pub const DEFAULT_PICOSECONDS_A_UNIT: u64 = 80;

    /// THE PROCESSOR TIME A TRANSACTION IS BILLED, in nanoseconds: what its
    /// own run took and what its stated proof gas stands for at
    /// `picoseconds_a_unit` (doc/consensus/claims-build.md, 4.7). The
    /// product is taken in 128 bits and rounded UP to a nanosecond, so
    /// stated gas above 0 is never billed as nothing at a rate above 0; a
    /// sum that does not fit 64 bits is the largest number that does. A
    /// rate of 0 bills nothing for proofs.
    ///
    /// The billing service (`vserver`, which has one build) calls this and
    /// nothing else does: it is no rule between two node programs, and it
    /// has no twin in C++.
    pub fn billed_time(nanoseconds: u64, proof_gas: u64, picoseconds_a_unit: u64) -> u64 {
        let proofs = (proof_gas as u128 * picoseconds_a_unit as u128).div_ceil(1000);
        u64::try_from(nanoseconds as u128 + proofs).unwrap_or(u64::MAX)
    }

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
    /// names, which is the one its signer read. With no block named the
    /// answer is the current pair: what a node holds a service's question
    /// to (doc/consensus/claims-build.md, 4.3). A sign-in names no block
    /// either, and is not held through this: the door that checks it goes
    /// by the pair of its node's signing head (3.5 there).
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
            || block
                .checked_sub(record.change_block)
                .is_some_and(|d| d >= REACH)
    }

    /// The record after the pair changes to `to` in block `block`.
    pub fn changed(record: &Record, block: u32, to: Pair) -> Record {
        Record {
            current: to,
            previous: record.current,
            change_block: block,
        }
    }

    /// The record of a chain that never set a pair (it has no row in native
    /// table 32, [`crate::ClaimGasRow`]): the pair it boots with as both
    /// pairs. PROVISIONAL as that pair is.
    pub const DEFAULT_RECORD: Record = Record {
        current: DEFAULT_PAIR,
        previous: DEFAULT_PAIR,
        change_block: 0,
    };

    /// Why a put of the record is refused (`doc/consensus/claims-build.md`,
    /// 4.2: G3 to G6).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum NotWritten {
        /// It keeps the pair in force and is not the record that is there.
        WithoutPair,
        /// It changes the pair, and the pair may not change in this block.
        TooSoon,
        /// It changes the pair and is not the record changed in this block.
        NotRecorded,
        /// It changes the pair, and the transaction that makes it has no
        /// claim.
        NoClaim,
        /// It changes the pair, and the proofs of the transaction that
        /// makes it are not accepted under the pair it writes.
        NotAccepted(Refusal),
    }

    impl std::fmt::Display for NotWritten {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                NotWritten::WithoutPair => {
                    f.write_str("ClaimGasRow changes its record without its pair")
                }
                NotWritten::TooSoon => {
                    f.write_str("the claim gas pair changed less than 1,048,576 blocks ago")
                }
                NotWritten::NotRecorded => f.write_str("ClaimGasRow does not record its change"),
                NotWritten::NoClaim => {
                    f.write_str("a transaction with no claim does not change the claim gas pair")
                }
                NotWritten::NotAccepted(refusal) => write!(
                    f,
                    "this transaction's proofs are not accepted under the claim gas pair it \
                     writes: {refusal}"
                ),
            }
        }
    }

    /// Whether the record `put` may be written where the record is
    /// `before`, in block `block` (`doc/consensus/claims-build.md`, 4.2: G3
    /// to G5). A put that keeps the pair in force keeps the whole record:
    /// it is the record put again. A put that changes the pair is made
    /// where the pair may change ([`may_change`]) and is the record changed
    /// in this block ([`changed`]): the pair that was in force as its
    /// previous pair, this block as its change block. No value of a limit
    /// or a setup is refused.
    pub fn written(before: &Record, put: &Record, block: u32) -> Result<(), NotWritten> {
        if put.current == before.current {
            return if put == before {
                Ok(())
            } else {
                Err(NotWritten::WithoutPair)
            };
        }
        if !may_change(before, block) {
            return Err(NotWritten::TooSoon);
        }
        if *put != changed(before, block, put.current) {
            return Err(NotWritten::NotRecorded);
        }
        Ok(())
    }

    /// Whether a transaction may make the put that CHANGES the pair to
    /// `put` (`doc/consensus/claims-build.md`, 4.2: G6). A change is made
    /// by a transaction that has a claim and whose own proofs are accepted
    /// under the pair it writes, as they were under the pair in force: so
    /// whoever changed the pair has shown, in the same transaction, that
    /// the same signers can change it again. A transaction with no claim
    /// shows nothing of what the new pair lets through, and changes none.
    ///
    /// `pattern` is the transaction's `claimBudget`. `runs` has, for each
    /// of its claims in their order, what the check of 4.3 kept of its run
    /// ([`Run`]). The runs are not made again: under `put` a run used what
    /// [`Run::used`] says, and the budget rules are those of every
    /// transaction ([`run_limit`], [`settle`]).
    pub fn changed_by(put: Pair, pattern: u16, runs: &[Run]) -> Result<(), NotWritten> {
        if runs.is_empty() {
            return Err(NotWritten::NoClaim);
        }
        let limit = run_limit(put, pattern, runs.len()).map_err(NotWritten::NotAccepted)?;
        if runs.iter().any(|run| run.used(put) > limit as u128) {
            return Err(NotWritten::NotAccepted(Refusal::RunOver));
        }
        // (No run is over the limit here, so the sum fits its 128 bits.)
        if runs.iter().map(|run| run.used(put)).sum::<u128>() > limit as u128 {
            return Err(NotWritten::NotAccepted(Refusal::TogetherOver));
        }
        Ok(())
    }

    /// A PAGE OF MEMORY IS PAID FOR (`doc/consensus/claims-build.md`, 4.1,
    /// "Memory"): each 64 KiB page that an instance of verify code holds,
    /// those its memory is made with and those it grows by, costs the
    /// chain's `setup` divided by this, ROUNDED DOWN. No third number in
    /// the chain's record: a chain that sets its `setup` sets its page. A
    /// `setup` under 4 makes a page free.
    pub const PAGES_A_SETUP: u64 = 4;

    /// What one page costs under a `setup` ([`PAGES_A_SETUP`]).
    pub const fn page(setup: u64) -> u64 {
        setup / PAGES_A_SETUP
    }

    /// What the check of one claim keeps of its run, apart from the pair
    /// it was made under: so that what the run used can be said again
    /// under another pair without making the run again ([`changed_by`]).
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Run {
        /// What the run used but for what hangs on the pair: the engine's
        /// count and the node's charges for its calls.
        pub counted: u64,
        /// How many codes it called: each drew one `setup`.
        pub called: u64,
        /// How many 64 KiB pages of memory its instances held, its own
        /// and those of the codes it called: each drew one [`page`].
        pub pages: u64,
    }

    impl Run {
        /// What the run used under `pair`, beyond the claim's own setup.
        /// (Each product fits 128 bits; their sum is held at the largest
        /// number where it does not, which is over every limit.)
        pub const fn used(&self, pair: Pair) -> u128 {
            (self.counted as u128)
                .saturating_add(self.called as u128 * pair.setup as u128)
                .saturating_add(self.pages as u128 * page(pair.setup) as u128)
        }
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

    /// What the budget leaves for the runs, in a transaction of `claims`
    /// claims that states `pattern`: the gas the pattern states under the
    /// pair's limit, less one `setup` for each claim. It is the most one
    /// claim's run may have used beyond its setup, and the most the runs
    /// may have used together ([`settle`] holds what they used to both).
    /// Refused: a budget other than 0 with no claim; a budget under the
    /// setups of its claims.
    ///
    /// This is the number and no more. How a node hands it to the runs as
    /// it makes them is the node's, and is written where the node's rules
    /// are: doc/consensus/claims-build.md, "The budget of a transaction:
    /// the checks, in their order".
    pub fn run_limit(pair: Pair, pattern: u16, claims: usize) -> Result<u64, Refusal> {
        let stated = gas(pair.limit, pattern);
        if claims == 0 {
            return if pattern == 0 {
                Ok(0)
            } else {
                Err(Refusal::NoClaim)
            };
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
            NoSigningHead::NamesAnotherBlock {
                headNum,
                refBlockIndex,
                refBlockNum,
            } => write!(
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
        claim_gas::Pair {
            limit: self.claimGasLimit,
            setup: self.claimGasSetup,
        }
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
        Tapos {
            expiration: self.headTime + Seconds::from_ticks(seconds),
            ..self.hash_tapos()
        }
    }

    /// GOING, with [`claim_gas::SIGNATURE_CHECK`]: the pattern for a
    /// transaction with `signatures` claims, one figure for each whatever
    /// checks it. THE FIGURE IS UNDER WHAT THE CHECK OF A P-384 OR OF A
    /// BLS SIGNATURE NEEDS: a transaction whose one claim is such a check
    /// and that states this is over its budget, and a node that holds
    /// transactions to their budgets refuses it (`a run is over the
    /// budget`); among more claims it is taken only where the others leave
    /// it room. Under the default pair the figure holds a check of a K1 or
    /// an R1 signature by the default verifier of its type. It
    /// stays for the signers that still count their claims
    /// (doc/consensus/claims-build.md, 3.4, "Signers that state their
    /// budget by a count of claims"). A signer that holds its keys states
    /// [`key_signature_budget`](Self::key_signature_budget); one that
    /// knows the verifier of each of its claims,
    /// [`crate::signature_budget`] under [`pair`](Self::pair).
    pub fn signature_budget(&self, signatures: usize) -> Option<u16> {
        claim_gas::budget(self.pair(), &vec![claim_gas::SIGNATURE_CHECK; signatures])
    }

    /// THE BUDGET BY THE TYPES OF THE KEYS, UNDER THIS HEAD'S PAIR: the
    /// pattern for a transaction whose claims are for `keys` (each the DER
    /// SubjectPublicKeyInfo of a key, as its claim holds it), one for each
    /// claim in the claims' order. It covers, for each key, one `setup`
    /// and what the check of a key of its type needs under this pair: its
    /// counted units, and the pages of its checker's instance at this
    /// head's price for a page ([`claim_gas::page`] of its `setup`), which
    /// is what a node of this chain charges them. One claim for each key
    /// and no other: a transaction with a claim that is for no key states
    /// its budget itself ([`crate::key_check_needs_under`] and a need for
    /// each other claim). What is refused, [`crate::key_signature_budget`]
    /// says: bytes that are no key of a known type, a type whose check is
    /// not measured, more than the chain's whole limit.
    pub fn key_signature_budget<K: AsRef<[u8]>>(
        &self,
        keys: impl IntoIterator<Item = K>,
    ) -> Result<u16, crate::NoSignatureBudget> {
        crate::key_signature_budget(self.pair(), keys)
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

    /// GOING, with [`signature_budget`](Self::signature_budget):
    /// [`hash_tapos`](Self::hash_tapos) with the budget stated for
    /// `claims` claims, each given the one figure: the check of a K1 or
    /// an R1 signature, or of a proof that needs no more. NOT the check of
    /// a P-384 or of a BLS signature, which needs more than the figure. A
    /// signer that holds its keys makes its header with
    /// [`hash_tapos_for_keys`](Self::hash_tapos_for_keys). `None` where
    /// the chain's limit does not cover the figure for each claim.
    pub fn hash_tapos_for(&self, claims: usize) -> Option<Tapos> {
        Some(Tapos {
            claimBudget: self.signature_budget(claims)?,
            ..self.hash_tapos()
        })
    }

    /// [`hash_tapos`](Self::hash_tapos) with the budget stated BY THE
    /// TYPES OF THE KEYS the transaction's claims are for
    /// ([`key_signature_budget`](Self::key_signature_budget)). Where a key
    /// is refused or the chain's limit does not cover the checks there is
    /// no header, so nothing is signed, and the refusal says why in words
    /// for whoever holds the key.
    pub fn hash_tapos_for_keys<K: AsRef<[u8]>>(
        &self,
        keys: impl IntoIterator<Item = K>,
    ) -> Result<Tapos, crate::NoSignatureBudget> {
        Ok(Tapos {
            claimBudget: self.key_signature_budget(keys)?,
            ..self.hash_tapos()
        })
    }
}

/// What a signing is for (`doc/consensus/claims.md`, sections 3 and 7):
/// the block the transaction names, by the header's index and by its whole
/// id, and the pair its budget is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignFor {
    pub ref_block_index: u8,
    /// What stands in the block's place in what the key signs.
    pub block_id: Checksum256,
    pub pair: claim_gas::Pair,
}

impl SignFor {
    /// A transaction: it names the block the head says to name.
    pub fn block(head: &SigningHead) -> SignFor {
        SignFor {
            ref_block_index: head.refBlockIndex,
            block_id: head.refBlockId,
            pair: head.pair(),
        }
    }

    /// A sign-in, which is never put in a block and names none: index 0,
    /// and [`NO_BLOCK_ID`] in the block's place. It is held to the chain's
    /// current pair, which is all it takes of a head.
    pub fn sign_in(pair: claim_gas::Pair) -> SignFor {
        SignFor {
            ref_block_index: 0,
            block_id: NO_BLOCK_ID,
            pair,
        }
    }
}

/// A transaction as it is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToSign {
    /// The packed transaction: what is sent, and what the id is of.
    pub packed: Vec<u8>,
    /// The transaction's id, SHA-256 of `packed`. No key signs it.
    pub id: Checksum256,
    /// What the key signs, and what the node's verify code is handed:
    /// [`signed_hash`] of the named block's whole id and `id`. A signer
    /// that is handed 32 bytes to sign as they are is handed these.
    pub signed_hash: Checksum256,
}

/// Why [`to_sign`] made nothing to sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NothingToSign {
    /// The header names another block than the one the signing is for
    /// ([`NOT_THE_HEADS_BLOCK`]).
    NotTheHeadsBlock,
    /// The chain's limit for proofs does not cover the checks of this
    /// many claims ([`limit_does_not_cover`]).
    LimitDoesNotCover(usize),
}

impl std::fmt::Display for NothingToSign {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NothingToSign::NotTheHeadsBlock => f.write_str(NOT_THE_HEADS_BLOCK),
            NothingToSign::LimitDoesNotCover(claims) => f.write_str(&limit_does_not_cover(*claims)),
        }
    }
}

impl std::error::Error for NothingToSign {}

/// `transaction`, whose claims are complete, as it is signed for
/// `sign_for`: its header states the smallest budget that covers one
/// signature check for each claim under that pair (none: 0); then its id,
/// and what the key signs.
///
/// Its header names the block it is signed for, by `sign_for`'s index (a
/// sign-in: 0), or nothing is made to sign: a header that names another
/// block would be signed with the id of a block it does not name. Nor is
/// anything made to sign where the chain's limit does not cover its
/// claims: a transaction with a claim never states the budget 0.
pub fn to_sign(mut transaction: Transaction, sign_for: &SignFor) -> Result<ToSign, NothingToSign> {
    if transaction.tapos.refBlockIndex != sign_for.ref_block_index {
        return Err(NothingToSign::NotTheHeadsBlock);
    }
    let needs = vec![claim_gas::SIGNATURE_CHECK; transaction.claims.len()];
    transaction.tapos.claimBudget = claim_gas::budget(sign_for.pair, &needs)
        .ok_or(NothingToSign::LimitDoesNotCover(needs.len()))?;
    let packed = psio::to_pssz(&transaction);
    let id = sha256(&packed);
    let signed_hash = signed_hash(&sign_for.block_id, &id);
    Ok(ToSign {
        packed,
        id,
        signed_hash,
    })
}

/// The signed transaction as it is pushed, packed: the packed transaction
/// ([`ToSign::packed`]) and its proofs, one for each claim in the claims'
/// order.
pub fn signed_transaction(packed: Vec<u8>, proofs: Vec<Vec<u8>>) -> Vec<u8> {
    psio::to_pssz(&crate::SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(packed),
        proofs,
        subjectiveData: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE FAULT: the words for one signature said of several, or the
    /// other way round.
    #[test]
    fn the_limits_words_count_the_signatures() {
        assert_eq!(
            [1, 2, 3].map(limit_does_not_cover),
            [
                "the chain's limit for proofs does not cover one signature",
                "the chain's limit for proofs does not cover 2 signatures",
                "the chain's limit for proofs does not cover 3 signatures",
            ]
        );
    }
}
