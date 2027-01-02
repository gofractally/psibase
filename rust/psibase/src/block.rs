#![allow(non_snake_case)]

use crate::{AccountNumber, MethodNumber, Seconds, TimePointSec, TimePointSec32, VMOptions};
use async_graphql::{InputObject, SimpleObject, Union};
use std::collections::BTreeSet;

// TODO: move
/// A hash of 32 bytes: a SHA-256, and so the id of a block or of a
/// transaction, the hash of a service's code, the root of a Merkle tree
/// (C++ `psibase::Checksum256`).
///
/// In every binary format, and as a key, it is its 32 bytes, as the array
/// of 32 bytes is. As text (JSON, plain or I-JSON, and GraphQL written as
/// text) it is 64 hex digits in a string: capitals when written, either
/// case when read, and text of any other length is not a value. In a
/// schema it is the custom type `Checksum256` over those bytes.
///
/// It dereferences to the array and converts to and from it.
#[derive(
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(transparent, custom = "Checksum256")]
pub struct Checksum256(pub [u8; 32]);

impl psio::json::TextForm for Checksum256 {
    fn to_text(&self, out: &mut String) {
        psio::to_hex_into(self.0, out);
    }
    fn from_text(text: &str) -> Option<Self> {
        psio::from_hex_array::<32>(text).ok().map(Checksum256)
    }
}
psio::json_text_form!(Checksum256);
psio::async_graphql_scalar!(Checksum256, "Checksum256", pql);

/// Prints as the array of 32 bytes does.
impl std::fmt::Debug for Checksum256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::ops::Deref for Checksum256 {
    type Target = [u8; 32];
    fn deref(&self) -> &[u8; 32] {
        &self.0
    }
}
impl std::ops::DerefMut for Checksum256 {
    fn deref_mut(&mut self) -> &mut [u8; 32] {
        &mut self.0
    }
}
impl From<[u8; 32]> for Checksum256 {
    fn from(bytes: [u8; 32]) -> Self {
        Checksum256(bytes)
    }
}
impl From<Checksum256> for [u8; 32] {
    fn from(hash: Checksum256) -> Self {
        hash.0
    }
}
/// What a SHA-256 hasher gives (`Sha256::finalize`), as the array takes it.
impl From<sha2::digest::Output<sha2::Sha256>> for Checksum256 {
    fn from(digest: sha2::digest::Output<sha2::Sha256>) -> Self {
        Checksum256(digest.into())
    }
}
impl AsRef<[u8]> for Checksum256 {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}
impl AsMut<[u8]> for Checksum256 {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}
impl std::borrow::Borrow<[u8]> for Checksum256 {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}
impl PartialEq<[u8; 32]> for Checksum256 {
    fn eq(&self, other: &[u8; 32]) -> bool {
        self.0 == *other
    }
}
impl PartialEq<Checksum256> for [u8; 32] {
    fn eq(&self, other: &Checksum256) -> bool {
        *self == other.0
    }
}
impl TryFrom<&[u8]> for Checksum256 {
    type Error = std::array::TryFromSliceError;
    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        <[u8; 32]>::try_from(bytes).map(Checksum256)
    }
}
impl TryFrom<Vec<u8>> for Checksum256 {
    type Error = Vec<u8>;
    fn try_from(bytes: Vec<u8>) -> Result<Self, Self::Error> {
        <[u8; 32]>::try_from(bytes).map(Checksum256)
    }
}
impl IntoIterator for Checksum256 {
    type Item = u8;
    type IntoIter = std::array::IntoIter<u8, 32>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<'a> IntoIterator for &'a Checksum256 {
    type Item = &'a u8;
    type IntoIter = std::slice::Iter<'a, u8>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

pub type BlockNum = u32;
pub type BlockTime = TimePointSec32;

/// A synchronous call
///
/// An Action represents a synchronous call between services.
/// It is the argument to [crate::native_raw::call] and can be fetched
/// using [crate::native_raw::getCurrentAction].
///
/// Transactions also contains actions requested by the
/// transaction authorizers.
#[derive(
    Debug,
    Clone,
    Default,
    SimpleObject,
    InputObject,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(custom = "Action")]
#[graphql(input_name = "ActionInput")]
#[graphql(complex)]
pub struct Action {
    /// Account sending the action
    pub sender: AccountNumber,

    /// Service to execute the action
    pub service: AccountNumber,

    /// Service method to execute
    pub method: MethodNumber,

    /// Data for the method
    #[graphql(skip_output)]
    pub rawData: Vec<u8>,
}

/// In GraphQL the bytes are hex text, as in JSON.
#[async_graphql::ComplexObject]
impl Action {
    #[allow(non_snake_case)]
    async fn rawData(&self) -> String {
        psio::to_hex(&self.rawData)
    }
}

/// The genesis action is the first action of the first transaction of
/// the first block. The action struct's fields are ignored, except
/// rawData, which contains this struct.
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
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
pub struct GenesisActionData {
    pub memo: String,
    pub services: Vec<GenesisService>,
    /// The chain's debug status (doc/consensus/host-api.md, section 6):
    /// set, its services may import `writeConsole`. Absent is false. It is
    /// in the genesis block, so under the chain id, and never changes.
    pub debug: Option<bool>,
}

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
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
pub struct GenesisService {
    pub service: AccountNumber,
    pub flags: u64,
    pub vmType: u8,
    pub vmVersion: u8,
    /// What `code` inflates to, in bytes: the first block's code is held
    /// to the checks of any stored code (doc/consensus/claims.md,
    /// section 5).
    pub inflatedSize: u32,
    /// The module, compressed: one Brotli stream
    pub code: Vec<u8>,
}

impl GenesisService {
    /// A service of the first block whose code is given as it is stored:
    /// one Brotli stream that inflates to `inflated_size` bytes. (A
    /// package holds plain modules: `PackagedService::get_genesis`
    /// compresses them as an install of the package does.)
    pub fn of_code(
        service: AccountNumber,
        flags: u64,
        vm_version: u8,
        code: Vec<u8>,
        inflated_size: u32,
    ) -> Self {
        GenesisService {
            service,
            flags,
            vmType: 0,
            vmVersion: vm_version,
            inflatedSize: inflated_size,
            code,
        }
    }

    /// A service of the first block whose module is compressed here,
    /// quickly ([`crate::compress_code_quick`]): for a test's chain, whose
    /// first block is made where it is used and whose code nobody stores
    /// again. THE BOOT OF A CHAIN FROM PACKAGES DOES NOT USE THIS: it
    /// stores the code an install of the package stores
    /// (`PackagedService::get_genesis`, [`crate::compress_code`]), so that
    /// the same package installed again by the same tool stores nothing
    /// twice.
    pub fn of_module(service: AccountNumber, flags: u64, vm_version: u8, module: &[u8]) -> Self {
        let size = u32::try_from(module.len()).expect("a module is under 4 GiB");
        Self::of_code(
            service,
            flags,
            vm_version,
            crate::compress_code_quick(module),
            size,
        )
    }
}

#[derive(
    Debug,
    Clone,
    Default,
    InputObject,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "ClaimInput")]
pub struct Claim {
    /// THE CODE THAT CHECKS THE CLAIM, BY THE HASH OF ITS CODE AS IT IS
    /// STORED: all 32 bytes (doc/consensus/claims-build.md, H.2). For a
    /// transaction's claim, code the chain holds; for a producer's, code
    /// the consensus record lists. 32 zero bytes name no code. No part of
    /// the 32 bytes is read by itself, and they are never an account's
    /// number.
    pub verifier: Checksum256,
    pub rawData: Vec<u8>,
}

/// In GraphQL the bytes of both members are hex text, as in JSON.
#[async_graphql::Object]
impl Claim {
    async fn verifier(&self) -> String {
        psio::to_hex(&self.verifier)
    }

    #[allow(non_snake_case)]
    #[graphql(name = "rawData")]
    async fn rawData(&self) -> String {
        psio::to_hex(&self.rawData)
    }
}

impl Claim {
    /// Whether the claim names no code: its 32 bytes are zero. A producer
    /// without a key has such a claim, with the empty proof; a
    /// transaction's is refused.
    pub fn names_no_code(&self) -> bool {
        self.verifier == [0; 32]
    }
}

/// What begins the bytes a node signs to show that it holds the key of a
/// claim, for the account that registers the key as a candidate
/// (doc/consensus/vectors/candidate-key.json). ASCII, no terminator.
pub const CANDIDATE_KEY_TAG: &str = "psibase:candidate-key:v1";

/// The bytes whose SHA-256 is [`candidate_key_digest`]: the tag, the
/// account as 8 bytes, least significant first, and the PSSZ of the claim.
pub fn candidate_key_preimage(account: AccountNumber, claim: &Claim) -> Vec<u8> {
    let mut bytes = CANDIDATE_KEY_TAG.as_bytes().to_vec();
    bytes.extend_from_slice(&account.value.to_le_bytes());
    bytes.extend_from_slice(&psio::to_pssz(claim));
    bytes
}

/// The digest a proof of possession of a block key is a signature of:
/// what the claim's verify service is given as the hash, with the claim
/// and the proof.
pub fn candidate_key_digest(account: AccountNumber, claim: &Claim) -> crate::Checksum256 {
    crate::sha256(&candidate_key_preimage(account, claim))
}

/// A transaction's header: 13 bytes, fixed for good
/// (`doc/consensus/claims.md`, gofractally/psibase#3275).
///
/// * `refBlockIndex` names one block of this chain ([`crate::named_block`]):
///   under 128, the newest block whose number has those low 7 bits; 128 or
///   more, the newest multiple of 8,192 whose number / 8,192 has those low
///   7 bits (a block a signer who is offline has days to sign for).
/// * The block's whole id is not in the transaction. It is in what a key
///   signs ([`crate::signed_hash`]): a signature made for one fork is no
///   signature on another.
/// * `claimBudget` states, in 16 bits, how much the checks of all its
///   claims may use ([`crate::claim_gas`]); 0 where it has no claim.
///
/// A transaction will be rejected if:
/// * It is not sequenced and it is expired, or expires further ahead than
///   Transact allows.
/// * It is sequenced (`SEQUENCED_FLAG`) and its sequence, carried in
///   `expiration`, is not above the last one its account used, or is too
///   far ahead of the block's time, or its reference block is too old
///   (gofractally/psibase#2512).
/// * It references a block that isn't on the current fork, or a block which
///   is too old. For best results, use the most-recent irreversible block which
///   meets the criteria.
#[derive(
    Debug,
    Clone,
    Default,
    SimpleObject,
    InputObject,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "TaposInput")]
#[psio(definition_will_not_change)]
pub struct Tapos {
    pub expiration: TimePointSec,
    pub flags: u16,
    pub refBlockIndex: u8,
    pub claimBudget: u16,
}

impl Tapos {
    pub const DO_NOT_BROADCAST_FLAG: u16 = 1 << 0;
    /// The transaction is sequenced (gofractally/psibase#2512): its
    /// `expiration` is not a time but a sequence number of the account that
    /// sends its first action. No code may read `expiration` without
    /// looking at this flag.
    pub const SEQUENCED_FLAG: u16 = 1 << 1;
    pub const VALID_FLAGS: u16 = 0x0003;

    /// Hash mode: Transact accepts an expiration that is after the block's
    /// time and at most this many seconds after it
    /// (`SystemService::hashWindow`).
    pub const HASH_WINDOW_SECONDS: i64 = 10;
    /// Hash mode: what a signer adds to the HEAD block's time (not to its
    /// own clock). Two seconds less than the window: the block that takes
    /// the transaction is later than the head the signer read.
    pub const HASH_SIGN_AHEAD_SECONDS: i64 = 8;
    /// Sequenced mode: a sequence may be at most this far above the
    /// block's time in seconds (`SystemService::maxSequenceAhead`).
    pub const MAX_SEQUENCE_AHEAD: u32 = 3600;
    /// Sequenced mode: the transaction is valid while the head is at most
    /// this many blocks after its reference block
    /// (`SystemService::sequencedLifetimeBlocks`).
    pub const SEQUENCED_LIFETIME_BLOCKS: u32 = 120;
    /// Sequenced mode by the block height (gofractally/psibase#3775): each
    /// height has this many sequence numbers, the first of them
    /// `height * SEQUENCES_PER_BLOCK`.
    pub const SEQUENCES_PER_BLOCK: u64 = 1024;
    /// The widest window the rule of gofractally/psibase#3775 can be set
    /// to: a sequence is never more than this many blocks' numbers above
    /// the first number of the block that takes it.
    pub const MAX_SEQUENCE_WINDOW_BLOCKS: u64 = 1 << 20;

    /// THE SEQUENCE A SIGNER SIGNS for an account: the head block's time
    /// in seconds, or one above the last it signed for the account
    /// (`last_signed`; 0: none), whichever is higher. Never 0: the chain
    /// accepts no sequence that is not above 0. The one rule of every
    /// signer: a process's memory ([`SequenceMemory`]) and a memory that
    /// is kept ([`sequence_after_kept`](Self::sequence_after_kept)).
    pub fn sequence_after(head_seconds: i64, last_signed: u32) -> u32 {
        let from_head = head_seconds.clamp(1, u32::MAX as i64) as u32;
        from_head.max(last_signed.saturating_add(1))
    }

    /// [`sequence_after`](Self::sequence_after) for a memory that is KEPT
    /// between runs (a browser's storage; `None`: nothing kept). One the
    /// chain could not hold is not believed: no block accepts a sequence
    /// more than [`MAX_SEQUENCE_AHEAD`](Self::MAX_SEQUENCE_AHEAD) above
    /// its time, and time does not go back, so an account's last sequence
    /// is never further above the head than that. A memory above it is of
    /// another chain that was served from the same address (a test chain
    /// started again), and is dropped.
    pub fn sequence_after_kept(head_seconds: i64, kept: Option<u32>) -> u32 {
        let held = |last: &u32| (*last as i64) <= head_seconds + Self::MAX_SEQUENCE_AHEAD as i64;
        Self::sequence_after(head_seconds, kept.filter(held).unwrap_or(0))
    }

    /// THE SEQUENCE A SIGNER SIGNS for an account by the head block's
    /// HEIGHT (gofractally/psibase#3775): the first number of that height,
    /// `head_num * SEQUENCES_PER_BLOCK`, or one above the last it signed
    /// for the account (`last_signed`; 0: none), whichever is higher. The
    /// whole number, in 64 bits, and never 0. The header carries its low
    /// 32 bits ([`sequenced_at_height`](Self::sequenced_at_height)).
    ///
    /// Until the rule of that issue lands a chain holds the number to
    /// today's rule, at most [`MAX_SEQUENCE_AHEAD`](Self::MAX_SEQUENCE_AHEAD)
    /// above the block's time in seconds: on a chain whose clock is the
    /// real one that bound is not reached while the chain has fewer than
    /// about 1.7 million blocks.
    pub fn sequence_at_height(head_num: u32, last_signed: u64) -> u64 {
        let from_head = head_num as u64 * Self::SEQUENCES_PER_BLOCK;
        from_head.max(last_signed.saturating_add(1))
    }

    /// [`sequence_at_height`](Self::sequence_at_height) for a memory that
    /// is KEPT between runs (a browser's storage; `None`: nothing kept). A
    /// kept number is believed while it is at most the first number of the
    /// block [`MAX_SEQUENCE_WINDOW_BLOCKS`](Self::MAX_SEQUENCE_WINDOW_BLOCKS)
    /// above the head: no setting of the window lets an account's last be
    /// higher. One above that is of another chain that was served from the
    /// same address, and is dropped.
    pub fn sequence_at_height_kept(head_num: u32, kept: Option<u64>) -> u64 {
        let most = (head_num as u64 + Self::MAX_SEQUENCE_WINDOW_BLOCKS) * Self::SEQUENCES_PER_BLOCK;
        let held = |last: &u64| *last <= most;
        Self::sequence_at_height(head_num, kept.filter(held).unwrap_or(0))
    }

    /// The expiration a hash-mode transaction is signed with, given the
    /// time of the head block the signer has just read.
    pub fn hash_expiration(head_time: TimePointSec) -> TimePointSec {
        head_time + Seconds::from_ticks(Self::HASH_SIGN_AHEAD_SECONDS)
    }

    /// The header of a HASH-MODE transaction (the default): it expires
    /// [`HASH_SIGN_AHEAD_SECONDS`](Self::HASH_SIGN_AHEAD_SECONDS) after
    /// `head_time`, the time of the head block, and names the block of
    /// `ref_block_index`. The chain remembers its id until it expires. For
    /// software that signs and sends at once, and for accounts several
    /// parties send from at the same time. The budget is 0 until the
    /// transaction is signed ([`crate::sign_transaction`] states it).
    pub fn hash(head_time: TimePointSec, ref_block_index: u8) -> Tapos {
        Tapos {
            expiration: Self::hash_expiration(head_time),
            flags: 0,
            refBlockIndex: ref_block_index,
            claimBudget: 0,
        }
    }

    /// The header of a SEQUENCED transaction: `sequence` is a number of
    /// the account that sends the first action, above the last one that
    /// account used (see [`SequenceMemory`] for how to choose it). Naming
    /// one of the last 128 blocks (`ref_block_index` below 128) it is
    /// valid for [`SEQUENCED_LIFETIME_BLOCKS`](Self::SEQUENCED_LIFETIME_BLOCKS)
    /// blocks after that block; naming a multiple of 8,192 (128 or more)
    /// it is valid while that block is the one its index names. For
    /// anything a person or a device confirms: no window of seconds can
    /// pass in the meantime. The budget is 0 until the transaction is
    /// signed.
    pub fn sequenced(sequence: u32, ref_block_index: u8) -> Tapos {
        Tapos {
            expiration: TimePointSec::from_ticks(sequence as i64),
            flags: Self::SEQUENCED_FLAG,
            refBlockIndex: ref_block_index,
            claimBudget: 0,
        }
    }

    /// The header of a SEQUENCED transaction whose sequence is a whole
    /// number by the block height
    /// ([`sequence_at_height`](Self::sequence_at_height)): `expiration`
    /// holds the low 32 bits of `sequence`, and the signer keeps the whole
    /// number. Everything else is as [`sequenced`](Self::sequenced) says.
    pub fn sequenced_at_height(sequence: u64, ref_block_index: u8) -> Tapos {
        Tapos {
            expiration: TimePointSec::from_ticks((sequence & 0xffff_ffff) as i64),
            flags: Self::SEQUENCED_FLAG,
            refBlockIndex: ref_block_index,
            claimBudget: 0,
        }
    }

    pub fn is_sequenced(&self) -> bool {
        self.flags & Self::SEQUENCED_FLAG != 0
    }

    /// What `expiration` holds, according to the flag. Code that reads the
    /// field reads it through this.
    pub fn replay_protection(&self) -> ReplayProtection {
        if self.is_sequenced() {
            ReplayProtection::Sequenced {
                sequence: self.expiration.ticks(),
            }
        } else {
            ReplayProtection::Hash {
                expiration: self.expiration,
            }
        }
    }
}

/// The two ways a transaction is kept from being applied twice
/// (gofractally/psibase#2512), and what its header's `expiration` field
/// holds in each. The signer chooses for each transaction; an account
/// needs no setting and may use both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayProtection {
    /// `expiration` is a time, a few seconds after the block's.
    Hash { expiration: TimePointSec },
    /// `expiration` is a sequence number of the first action's sender.
    /// (As wide as the field; the chain accepts none that is not above 0
    /// or does not fit 32 bits.)
    Sequenced { sequence: i64 },
}

/// The last sequence signed for each account, so that a signer which signs
/// several sequenced transactions of one account in a row gives each a
/// higher one than the one before:
///
/// `S = max(the head block's time in seconds, the last S signed + 1)`.
///
/// Nothing is asked of the chain: a sequence at the head's time is above
/// every sequence the account used more than a moment ago, and a burst
/// runs ahead of the clock (at most
/// [`Tapos::MAX_SEQUENCE_AHEAD`] ahead: the chain refuses more).
#[derive(Debug, Default, Clone)]
pub struct SequenceMemory {
    last: std::collections::HashMap<AccountNumber, u32>,
}

impl SequenceMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sequence to sign for `account`, and remembers it.
    pub fn next(&mut self, account: AccountNumber, head_time: TimePointSec) -> u32 {
        let last = self.last.entry(account).or_insert(0);
        *last = Tapos::sequence_after(head_time.ticks(), *last);
        *last
    }
}

/// [`SequenceMemory::next`] on the one memory of this process: what every
/// signer in a process should use, so that two of them signing for one
/// account do not give the same sequence.
pub fn next_sequence(account: AccountNumber, head_time: TimePointSec) -> u32 {
    static MEMORY: std::sync::OnceLock<std::sync::Mutex<SequenceMemory>> =
        std::sync::OnceLock::new();
    MEMORY
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .next(account, head_time)
}

/// The last sequence signed for each account under the rule by the block
/// height (gofractally/psibase#3775), whole, in 64 bits:
///
/// `N = max(the head's height * 1024, the last N signed + 1)`.
///
/// Nothing is asked of the chain. A signer that is told the account's
/// last by a refusal ([`refused_sequence_last_whole`]) raises its memory
/// to it and signs once more.
#[derive(Debug, Default, Clone)]
pub struct HeightSequenceMemory {
    last: std::collections::HashMap<AccountNumber, u64>,
}

impl HeightSequenceMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sequence to sign for `account` at a head of height
    /// `head_num`, and remembers it.
    pub fn next(&mut self, account: AccountNumber, head_num: u32) -> u64 {
        let last = self.last.entry(account).or_insert(0);
        *last = Tapos::sequence_at_height(head_num, *last);
        *last
    }

    /// Remembers `chain_last`, the account's last sequence as the chain
    /// named it, where it is above what is remembered. Never lowers.
    pub fn raise(&mut self, account: AccountNumber, chain_last: u64) {
        let last = self.last.entry(account).or_insert(0);
        *last = (*last).max(chain_last);
    }

    /// Forgets what is remembered for `account`.
    pub fn forget(&mut self, account: AccountNumber) {
        self.last.remove(&account);
    }
}

fn height_memory() -> std::sync::MutexGuard<'static, HeightSequenceMemory> {
    static MEMORY: std::sync::OnceLock<std::sync::Mutex<HeightSequenceMemory>> =
        std::sync::OnceLock::new();
    MEMORY
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// [`HeightSequenceMemory::next`] on the one memory of this process for
/// sequences by the block height: what every signer in a process should
/// use, so that two of them signing for one account do not give the same
/// sequence. It is not the memory of [`next_sequence`].
pub fn next_sequence_at_height(account: AccountNumber, head_num: u32) -> u64 {
    height_memory().next(account, head_num)
}

/// [`HeightSequenceMemory::raise`] on that memory: what a signer does with
/// the last a refusal names ([`refused_sequence_last_whole`]) before it
/// signs once more.
pub fn raise_sequence_at_height(account: AccountNumber, chain_last: u64) {
    height_memory().raise(account, chain_last)
}

/// [`HeightSequenceMemory::forget`] on that memory: what a signer does
/// after the window refusal ([`is_sequence_window_refusal`]) before it
/// reads the head again and signs once more.
pub fn forget_sequence_at_height(account: AccountNumber) {
    height_memory().forget(account)
}

/// Whether the node's words say that a sequenced transaction's sequence is
/// not above its account's last: Accounts' refusal of a trial (the `text`
/// of the refusal, which Transact passes up as its own), and RTransact's
/// two answers for one that was waiting
/// (packages/system/Transact/PUSH-LEVELS.md). The one reader of those
/// words for every signer in Rust.
// (Accounts refuses inside Transact's own run of the transaction, so the
// words reach the pusher as the top-level failure's text only while a
// callee's text is passed up: the open decision of host-api.md 15.6.)
pub fn is_sequence_refusal(words: &str) -> bool {
    words.contains("is not above the last of ")
        || words.contains("or another of its account with the same sequence, was applied")
        || words.contains("A later transaction of this account was applied")
}

/// The account's last sequence, as a refusal for a used sequence names it
/// (Accounts: `transaction sequence S is not above the last of <account>,
/// L: ...`): `Some(L)`. `Some(0)` for the refusals of a sequence that do
/// not name it, and for a last above 32 bits
/// ([`refused_sequence_last_whole`] reads that one); `None` where the
/// words are no such refusal ([`is_sequence_refusal`]).
pub fn refused_sequence_last(words: &str) -> Option<u32> {
    refused_sequence_last_whole(words).map(|last| u32::try_from(last).unwrap_or(0))
}

/// [`refused_sequence_last`] with the account's last read whole, in 64
/// bits: a last above 32 bits, which the rule by the block height
/// (gofractally/psibase#3775) reaches, is read as it is named.
pub fn refused_sequence_last_whole(words: &str) -> Option<u64> {
    if !is_sequence_refusal(words) {
        return None;
    }
    let named = words
        .split("is not above the last of ")
        .nth(1)
        .and_then(|rest| rest.split(", ").nth(1))
        .and_then(|rest| rest.split(':').next())
        .and_then(|last| last.trim().parse::<u64>().ok());
    Some(named.unwrap_or(0))
}

/// Whether the node's words say that a sequenced transaction's sequence
/// is outside the window of the block that would take it
/// (gofractally/psibase#3775). The chain says these words from the landing
/// of that rule on; no chain says them before. A signer that reads them
/// forgets what it remembers for the account
/// ([`forget_sequence_at_height`]), reads the head again and signs once
/// more.
pub fn is_sequence_window_refusal(words: &str) -> bool {
    words.contains("is outside the window of block ")
}

#[derive(
    Debug,
    Clone,
    Default,
    SimpleObject,
    InputObject,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "TransactionInput")]
pub struct Transaction {
    pub tapos: Tapos,
    pub actions: Vec<Action>,
    pub claims: Vec<Claim>,
}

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
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
pub struct SignedTransaction {
    /// The packed transaction: a byte list holding the PSSZ of a
    /// `Transaction` (C++ `psio::nested<Transaction>`).
    pub transaction: psio::pssz::Nested<Transaction>,
    pub proofs: Vec<Vec<u8>>,
    pub subjectiveData: Option<Vec<Vec<u8>>>,
}

pub type TermNum = u32;

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "ProducerInput")]
pub struct Producer {
    pub name: AccountNumber,
    /// The key the producer signs blocks with (and, unless `finality` is
    /// set, everything else it signs as a producer).
    pub auth: Claim,
    /// The key the producer signs for a block's finality with, where that
    /// is another key than `auth` (C++ `Producer::finality`,
    /// gofractally/psibase#2399). Absent: `auth`. A trailing optional: a
    /// producer without it has the bytes it had before the member existed.
    pub finality: Option<Claim>,
}

impl Producer {
    /// The claim that signs for finality (C++ `Producer::finalityClaim`)
    pub fn finality_claim(&self) -> &Claim {
        self.finality.as_ref().unwrap_or(&self.auth)
    }
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CftConsensus {
    pub producers: Vec<Producer>,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct BftConsensus {
    pub producers: Vec<Producer>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Union,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum ConsensusData {
    CftConsensus(CftConsensus),
    BftConsensus(BftConsensus),
}

/// A default C++ `std::variant` holds its first alternative.
impl Default for ConsensusData {
    fn default() -> Self {
        ConsensusData::CftConsensus(CftConsensus::default())
    }
}

impl ConsensusData {
    pub fn producers(&self) -> &Vec<Producer> {
        match self {
            ConsensusData::CftConsensus(cft) => &cft.producers,
            ConsensusData::BftConsensus(bft) => &bft.producers,
        }
    }
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct ConsensusBytes {
    pub consensusVariantIdx: u8,
    pub consensusData: Vec<u8>,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(complex)]
pub struct BlockHeaderAuthAccount {
    pub codeNum: AccountNumber,
    #[graphql(skip_output)]
    pub codeHash: Checksum256,
    pub vmType: u8,
    pub vmVersion: u8,
}

/// In GraphQL the bytes are hex text, as in JSON.
#[async_graphql::ComplexObject]
impl BlockHeaderAuthAccount {
    #[allow(non_snake_case)]
    async fn codeHash(&self) -> String {
        psio::to_hex(&self.codeHash)
    }
}

/// The wasm configuration a block header commits to (C++
/// `psibase::BlockHeaderWasmConfig`, `block.hpp`). It has the members of
/// [`crate::WasmConfigRow`] but not its defaults: a default
/// `BlockHeaderWasmConfig` is all zeros (`uniformVMOptions(0)`), where a
/// default `WasmConfigRow` holds a chain's default limits for
/// transactions (the default limits for proofs are
/// [`crate::WasmConfigRow::default_for`] of their table, which a header
/// says where the chain holds no row of them). The encoding does not
/// depend on defaults (PSSZ prunes only absent trailing optionals), so
/// the two are the same bytes for the same values.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct BlockHeaderWasmConfig {
    pub numExecutionMemories: u32,
    pub vmOptions: VMOptions,
}

impl Default for BlockHeaderWasmConfig {
    fn default() -> Self {
        BlockHeaderWasmConfig {
            numExecutionMemories: 0,
            vmOptions: VMOptions::uniform(0),
        }
    }
}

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
pub struct Consensus {
    pub data: ConsensusData,
    pub services: Vec<BlockHeaderAuthAccount>,
    pub wasmConfig: BlockHeaderWasmConfig,
    /// How a block's finality is proved (C++ `Consensus::aggregateFinality`,
    /// gofractally/psibase#2399). Absent: one signature of each producer
    /// that committed. Set: one signature, the sum of the signatures of the
    /// producers a bitmap names, checked by the listed code of this hash:
    /// the bare 32 bytes, as a claim names its code
    /// (doc/consensus/claims-build.md, H.2). Whatever makes a `Consensus`
    /// from another one carries it over. A trailing optional: a consensus
    /// without it has the bytes and the hash it had before the member
    /// existed.
    pub aggregateFinality: Option<Checksum256>,
}

impl Consensus {
    /// LISTED CODE, BY ITS HASH (doc/consensus/claims-build.md, 5.2): the
    /// entry of `services` of `vmType` 0 whose `codeHash` is `hash`, if
    /// the record has one. All 32 bytes are compared, and nothing of an
    /// entry's account.
    ///
    /// 32 zero bytes name no code, and nothing is listed under them. An
    /// entry of another `vmType` is not listed code. Where two entries
    /// have the hash (two accounts that hold one code), the first in the
    /// record's order.
    pub fn listed(&self, hash: &Checksum256) -> Option<&BlockHeaderAuthAccount> {
        Self::listed_in(&self.services, hash)
    }

    /// [`Consensus::listed`], asked of a record's `services` where they
    /// are kept apart from the record.
    ///
    /// THE ONE PLACE THAT SAYS WHAT A LIST HOLDS UNDER A HASH: whoever
    /// reads a consensus record, or its list, for the code a claim names
    /// asks one of the two, a node for its own chain's record and a
    /// service for another chain's.
    pub fn listed_in<'a>(
        services: &'a [BlockHeaderAuthAccount],
        hash: &Checksum256,
    ) -> Option<&'a BlockHeaderAuthAccount> {
        Self::listed_code(services).find(|entry| entry.codeHash == *hash)
    }

    /// WHICH ENTRIES OF A LIST ARE LISTED CODE, in the list's order: those
    /// of `vmType` 0, under a hash that names code. Said here once:
    /// [`Consensus::listed_in`] finds one of them by its hash, and the
    /// claims rule below asks all of them at once.
    fn listed_code(
        services: &[BlockHeaderAuthAccount],
    ) -> impl Iterator<Item = &BlockHeaderAuthAccount> {
        services
            .iter()
            .filter(|entry| entry.vmType == 0 && entry.codeHash != [0; 32])
    }

    /// THE CODE THE RECORD'S CLAIMS NAME: of each producer's `auth`, of its
    /// `finality` where it has one, and `aggregateFinality`, in that order
    /// of the record, each hash once. A claim of 32 zero bytes names no
    /// code and gives none.
    ///
    /// THE ONE PLACE THAT SAYS WHICH CLAIMS A RECORD HAS: the claims rule
    /// below is asked of these, and so is whatever holds the code under a
    /// producer's claim in place (doc/consensus/claims-build.md, 5.2). A
    /// member of the record that names code is added here and nowhere else.
    ///
    /// What it costs grows with the record and not with its square: a
    /// hash is known for named before by a set, not by a walk over those
    /// before it. A node asks this of a record a peer sent before it has
    /// checked any signature.
    pub fn claimed_code(&self) -> Vec<Checksum256> {
        let mut named: Vec<Checksum256> = Vec::new();
        let mut seen: BTreeSet<Checksum256> = BTreeSet::new();
        let mut name = |hash: &Checksum256| {
            if *hash != [0; 32] && seen.insert(*hash) {
                named.push(*hash);
            }
        };
        for producer in self.data.producers() {
            name(&producer.auth.verifier);
            if let Some(finality) = &producer.finality {
                name(&finality.verifier);
            }
        }
        if let Some(aggregate) = &self.aggregateFinality {
            name(aggregate);
        }
        named
    }

    /// THE CLAIMS RULE (doc/consensus/claims-build.md, 5.2; header-v2.md,
    /// L5): every claim of the record names listed code of the record's
    /// own list ([`Consensus::listed`]), or names no code.
    ///
    /// The rule is here and nowhere else: a node asks it of a header's
    /// record and of a record a service writes, at the service's put of
    /// the status row. No service asks it: where a service asks for a
    /// set, the node decides. A node does not ask it of a first block's
    /// record yet: that is step 5d of the same text.
    ///
    /// The list is read once, into a set of the hashes it holds code
    /// under, and each claimed hash is asked of the set: the list is not
    /// walked again for every claim.
    pub fn claims_are_listed(&self) -> bool {
        let listed: BTreeSet<&Checksum256> = Self::listed_code(&self.services)
            .map(|entry| &entry.codeHash)
            .collect();
        self.claimed_code()
            .iter()
            .all(|hash| listed.contains(&hash))
    }
}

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
pub struct PendingConsensus {
    pub consensus: Consensus,
    pub blockNum: BlockNum,
}

/// This commits to all the state used to verify block signatures.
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
pub struct JointConsensus {
    pub current: Consensus,
    pub next: Option<PendingConsensus>,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
pub struct BlockHeaderCode {
    pub vmType: u8,
    pub vmVersion: u8,
    pub code: Vec<u8>,
}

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
pub struct BlockHeader {
    pub previous: Checksum256,
    pub blockNum: BlockNum,
    pub time: BlockTime,
    pub producer: AccountNumber,
    pub term: TermNum,
    pub commitNum: BlockNum,

    // Holds a sha256 of the current JointConsensus
    pub consensusState: Checksum256,

    // The hash of the transactions in the block: of the root of a tree
    // over what a node needs of the block's body to compute the state
    // (a leaf for each transaction with the subjective data recorded
    // for it, and one for each section after the proofs) and of the hash
    // of the proofs (doc/consensus/block-sections.md,
    // [`crate::BlockHashes`]). One transaction can be shown to be in the
    // block by a path of the tree, without the block's body. It does not
    // depend on execution, so it can be verified early. It is where
    // `trxMerkleRoot` was and as long: a reader that knows the header as
    // it was (a service compiled then) reads every member it knows.
    pub trxHash: Checksum256,

    // The merkle root of events generated while processing the block.
    // It is zero-initialized at the start of a block and
    // may be updated by services..
    pub eventMerkleRoot: Checksum256,

    // If newConsensus is set, activates joint consensus on
    // this block. Joint consensus must not be active already.
    // Joint consensus ends after this block becomes irreversible.
    pub newConsensus: Option<Consensus>,

    // This contains the code for authServices
    // It MUST contain all code that was added in this block
    // It MUST NOT contain code that is not in authServices
    // It MAY contain code that is unchanged from the previous block
    // authCode MUST NOT be included when calculating a block hash.
    pub authCode: Option<Vec<BlockHeaderCode>>,

    // The state delta of the block before this one: the rows that block
    // wrote in the covered databases, in canonical form
    // (doc/consensus/state-deltas.md). Absent in the first block of a
    // chain, which has no block before it; set in every other block.
    // It is part of the block hash. A trailing optional: a header
    // without it has the bytes it had before the member existed.
    pub previousDelta: Option<StateDeltaRef>,

    // The delta set this block reveals
    // (doc/consensus/delta-set-attestation.md, C5): the state at block
    // `through` is the set `id`, by the commits of two thirds of the
    // producers that the chain holds. Absent in a block that reveals
    // none. It is part of the block hash. A trailing optional: a header
    // without it has the bytes it had before the member existed.
    pub deltaSet: Option<DeltaSetRef>,

    /// The root of the deployment tree as this block leaves it
    /// (doc/consensus/deployment-directory.md): of every account's code
    /// and code entries. It is part of the block's id, in a light record
    /// too. The member is the last and is optional in the bytes, so this
    /// type reads and packs a header without it; THE RULE is the node's:
    /// every header of every chain has it, a chain's first block
    /// included, and a block whose header has none is refused.
    pub deploymentRoot: Option<Checksum256>,
}

/// What names an attested delta set
/// (doc/consensus/delta-set-attestation.md, section 3): the checkpoint
/// and the sha256 of the set's directory block.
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
#[psio(definition_will_not_change)]
pub struct DeltaSetRef {
    pub through: BlockNum,
    pub id: Checksum256,
}

/// A producer's commitment to the delta set it has at a checkpoint, made
/// before any producer shows the set's id
/// (doc/consensus/delta-set-attestation.md, section 3). It carries no
/// claim: the key is the producer's block-signing key as the state has
/// it at the block that includes the commit (C1).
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
pub struct DeltaCommit {
    pub producer: AccountNumber,
    /// The checkpoint.
    pub through: BlockNum,
    /// [`delta_commit_hash`] of the set id, `producer` and `through`.
    pub commit: Checksum256,
    /// The producer's signature over [`delta_commit_signed`].
    pub proof: Vec<u8>,
}

/// `commit` of a [`DeltaCommit`]: sha256(set id ++ producer ++ through),
/// the producer as the 8 bytes of its number and the checkpoint as 4,
/// both little-endian (44 bytes are hashed).
pub fn delta_commit_hash(
    set: &Checksum256,
    producer: AccountNumber,
    through: BlockNum,
) -> Checksum256 {
    let mut bytes = [0u8; 44];
    bytes[..32].copy_from_slice(&set[..]);
    bytes[32..40].copy_from_slice(&producer.value.to_le_bytes());
    bytes[40..].copy_from_slice(&through.to_le_bytes());
    crate::sha256(&bytes)
}

/// The bytes a [`DeltaCommit`]'s `proof` signs: the 16 bytes
/// `psibase.dcommit\0`, then producer (8 bytes), through (4 bytes), both
/// little-endian, and commit (32 bytes): 60 bytes. The first 16 keep the
/// signature from being one of anything else the key signs.
pub fn delta_commit_signed(
    producer: AccountNumber,
    through: BlockNum,
    commit: &Checksum256,
) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(60);
    bytes.extend_from_slice(b"psibase.dcommit\0");
    bytes.extend_from_slice(&producer.value.to_le_bytes());
    bytes.extend_from_slice(&through.to_le_bytes());
    bytes.extend_from_slice(&commit[..]);
    bytes
}

/// What names a state delta (doc/consensus/state-deltas.md): the sha256 of
/// the root of its IPFS file, and the length of its canonical bytes.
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
#[psio(definition_will_not_change)]
pub struct StateDeltaRef {
    pub id: Checksum256,
    pub size: u64,
}

/// A block: its header and its body in three parallel sections, each with
/// one entry for each transaction, in the order the transactions were
/// applied (doc/consensus/block-sections.md). Entry `i` of the three
/// sections is what a `SignedTransaction` holds for transaction `i`.
///
/// `transactions` and `subjectiveData` are what a node needs to compute
/// the state. `proofs` is what a node needs to verify that the
/// transactions were authorized. That section is the last member and
/// optional: a block may travel and be stored without it, and is then
/// still the same block, with the same id. `proofHash` stands for it: the
/// header's `trxHash` is over the root of the tree of the first two
/// sections and `proofHash`, so a block without its proofs is verified
/// against its header as a block with them is.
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
pub struct Block {
    pub header: BlockHeader,
    /// The packed transactions (each the PSSZ of a `Transaction`).
    pub transactions: Vec<psio::pssz::Nested<Transaction>>,
    /// For each transaction, the results of its subjective calls, as the
    /// producer recorded them.
    pub subjectiveData: Vec<Vec<Vec<u8>>>,
    /// The hash of the proofs section, whether or not the section is
    /// there ([`crate::proof_hash`]).
    pub proofHash: Checksum256,
    /// For each transaction, one proof for each of its claims. `None`: the
    /// block without its proofs section.
    pub proofs: Option<Vec<Vec<Vec<u8>>>>,
    /// The block's record of failed events (index requests that an index
    /// service did not index): a section of its own, written when the
    /// index threads have finished the block. Present exactly when an
    /// index request of the block failed. The header's `trxHash` covers
    /// it: it is a leaf of the tree, after the transactions'
    /// (doc/consensus/header-v2.md, section 10).
    pub failedEvents: Option<Vec<u8>>,
    /// The commits to delta sets this block includes
    /// (doc/consensus/delta-set-attestation.md, C2), in the order the
    /// block applies them. Present exactly when the block includes one.
    /// The header's `trxHash` covers the section: it is a leaf of the
    /// tree, after that of the record of failed events.
    pub deltaCommits: Option<Vec<DeltaCommit>>,
}

/// A block's sections do not have one entry each for each transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionsDiffer;

impl std::fmt::Display for SectionsDiffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("block sections differ in length")
    }
}
impl std::error::Error for SectionsDiffer {}

impl Block {
    /// A block that holds its header only: nothing of its body, and so
    /// nothing its `trxHash` could be compared with.
    pub fn header_only(header: BlockHeader) -> Block {
        Block {
            header,
            transactions: Vec::new(),
            subjectiveData: Vec::new(),
            proofHash: Checksum256::default(),
            proofs: None,
            failedEvents: None,
            deltaCommits: None,
        }
    }

    /// Every section that is there has one entry for each transaction.
    pub fn check_sections(&self) -> Result<(), SectionsDiffer> {
        let n = self.transactions.len();
        if self.subjectiveData.len() != n || self.proofs.as_ref().is_some_and(|p| p.len() != n) {
            return Err(SectionsDiffer);
        }
        Ok(())
    }

    /// Puts an applied transaction's three parts at the end of the three
    /// sections. Nothing is copied. (A block without a proofs section
    /// drops the proofs.)
    pub fn push(&mut self, trx: SignedTransaction) {
        self.transactions.push(trx.transaction);
        self.subjectiveData
            .push(trx.subjectiveData.unwrap_or_default());
        if let Some(proofs) = &mut self.proofs {
            proofs.push(trx.proofs);
        }
    }

    /// The same block without its proofs section.
    pub fn without_proofs(mut self) -> Block {
        self.proofs = None;
        self
    }

    /// Takes the body apart into its transactions, in order, and leaves
    /// the sections empty (a missing proofs section stays missing). A
    /// transaction of a block without proofs has none.
    pub fn take_transactions(&mut self) -> impl Iterator<Item = SignedTransaction> {
        let transactions = std::mem::take(&mut self.transactions);
        let subjective = std::mem::take(&mut self.subjectiveData);
        let mut proofs = self.proofs.as_mut().map(std::mem::take).map(Vec::into_iter);
        transactions
            .into_iter()
            .zip(subjective)
            .map(move |(transaction, subjective)| SignedTransaction {
                transaction,
                proofs: proofs.as_mut().and_then(Iterator::next).unwrap_or_default(),
                subjectiveData: Some(subjective),
            })
    }
}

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
pub struct SignedBlock {
    pub block: Block,
    pub signature: Vec<u8>,
    /// Additional signatures, where the consensus algorithm requires them.
    pub auxConsensusData: Option<Vec<u8>>,
}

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
pub struct BlockInfo {
    pub header: BlockHeader,
    pub blockId: Checksum256,
}

/// The key form of a [`Claim`] (C++ `psibase::ClaimKey`).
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
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
pub struct ClaimKey {
    pub service: AccountNumber,
    pub rawData: Vec<u8>,
}

#[cfg(test)]
mod listed_tests {
    use super::*;
    use std::str::FromStr;

    fn entry(name: &str, code_hash: Checksum256, vm_type: u8) -> BlockHeaderAuthAccount {
        BlockHeaderAuthAccount {
            codeNum: AccountNumber::from_str(name).unwrap(),
            codeHash: code_hash,
            vmType: vm_type,
            vmVersion: 0,
        }
    }

    /// The first `same` bytes of `hash`, and after them bytes that each
    /// differ from its own.
    fn sharing(hash: &Checksum256, same: usize) -> Checksum256 {
        let mut other = *hash;
        for byte in &mut other[same..] {
            *byte = !*byte;
        }
        other
    }

    /// A hash that BEGINS WITH EIGHT ZERO BYTES and names code all the
    /// same: its other 24 bytes are `rest`, which is not 0. Only all 32
    /// zero bytes name no code, and a reader that asked the first eight
    /// would take this hash for none.
    fn eight_zeros_then(rest: u8) -> Checksum256 {
        assert_ne!(rest, 0);
        Checksum256(std::array::from_fn(|i| if i < 8 { 0 } else { rest }))
    }

    /// doc/consensus/claims-build.md, 5.10, test 1.
    #[test]
    fn listed_finds_an_entry_by_its_hash() {
        let k1: Checksum256 = Checksum256(std::array::from_fn(|i| i as u8 + 1));
        let r1: Checksum256 = Checksum256(std::array::from_fn(|i| 0x80 + i as u8));
        let other_vm: Checksum256 = [5; 32].into();
        let both_vms: Checksum256 = [6; 32].into();
        let services = vec![
            entry("verify-k1", k1, 0),
            entry("verify-r1", r1, 0),
            // Code of another kind of machine is not listed code
            entry("verify-vm1", other_vm, 1),
            // One hash under both kinds, the other kind first: the entry
            // of vmType 0 is the listed one
            entry("verify-two", both_vms, 1),
            entry("verify-two", both_vms, 0),
            // 32 zero bytes name no code, though an entry has them
            entry("verify-zero", [0; 32].into(), 0),
            // A hash that begins with eight zero bytes names code
            entry("verify-lead0", eight_zeros_then(0x11), 0),
        ];
        let first_8 = sharing(&k1, 8);
        let first_31 = sharing(&k1, 31);
        let cases: [(&str, Checksum256, Option<usize>); 10] = [
            ("the first entry's hash", k1, Some(0)),
            ("the second entry's hash", r1, Some(1)),
            ("a hash no entry has", [9; 32].into(), None),
            ("an entry's first 8 bytes, then others", first_8, None),
            ("an entry's first 31 bytes, then another", first_31, None),
            ("32 zero bytes", [0; 32].into(), None),
            ("the hash of an entry of another vmType", other_vm, None),
            ("a hash under both kinds of machine", both_vms, Some(4)),
            (
                "an entry's hash that begins with eight zero bytes",
                eight_zeros_then(0x11),
                Some(6),
            ),
            (
                "eight zero bytes, then others than that entry's",
                eight_zeros_then(0x12),
                None,
            ),
        ];
        let record = Consensus {
            services: services.clone(),
            ..Consensus::default()
        };
        for (what, hash, index) in cases {
            let entry = index.map(|index| &services[index]);
            assert_eq!(record.listed(&hash), entry, "of a record: {what}");
            assert_eq!(
                Consensus::listed_in(&services, &hash),
                entry,
                "of a bare list: {what}"
            );
        }

        // A record and a list with no entry list nothing
        assert_eq!(Consensus::default().listed(&k1), None);
        assert_eq!(Consensus::listed_in(&[], &k1), None);
    }

    fn claim(verifier: Checksum256) -> Claim {
        Claim {
            verifier,
            rawData: vec![1, 2, 3],
        }
    }

    fn producer(name: &str, auth: Checksum256, finality: Option<Checksum256>) -> Producer {
        Producer {
            name: AccountNumber::from_str(name).unwrap(),
            auth: claim(auth),
            finality: finality.map(claim),
        }
    }

    /// A claim names no code by ALL 32 bytes: one that begins with eight
    /// zero bytes, or ends with 31, names code.
    #[test]
    fn a_claim_names_no_code_by_all_32_bytes() {
        assert!(claim([0; 32].into()).names_no_code());
        assert!(Claim::default().names_no_code());
        let last_alone: Checksum256 = Checksum256(std::array::from_fn(|i| (i == 31) as u8));
        let first_alone: Checksum256 = Checksum256(std::array::from_fn(|i| (i == 0) as u8));
        for (what, hash) in [
            ("eight zero bytes, then others", eight_zeros_then(0x11)),
            ("31 zero bytes, then one that is not", last_alone),
            ("one byte that is not zero, then 31 that are", first_alone),
            ("no zero byte", [7; 32].into()),
        ] {
            assert!(!claim(hash).names_no_code(), "{what}");
        }
    }

    /// doc/consensus/claims-build.md, 5.10, test 1a: the claims rule
    /// (5.2; header-v2.md, L5). Every claim of a record names an entry of
    /// the record's own list, or names no code.
    #[test]
    fn the_claims_rule_is_the_librarys() {
        const NONE: Checksum256 = Checksum256([0; 32]);
        let k1: Checksum256 = Checksum256(std::array::from_fn(|i| i as u8 + 1));
        let bls: Checksum256 = Checksum256(std::array::from_fn(|i| 0x80 + i as u8));
        let other_vm: Checksum256 = [5; 32].into();
        let unlisted: Checksum256 = [9; 32].into();
        let lead0 = eight_zeros_then(0x11);
        let lead0_unlisted = eight_zeros_then(0x12);
        let services = vec![
            entry("verify-k1", k1, 0),
            entry("verify-bls", bls, 0),
            entry("verify-vm1", other_vm, 1),
            entry("verify-lead0", lead0, 0),
        ];
        type Case = (
            &'static str,
            Vec<Producer>,
            Option<Checksum256>,
            // what the claims name, each code once in the order of the
            // record, and whether the rule holds
            Vec<Checksum256>,
            bool,
        );
        let cases: Vec<Case> = vec![
            ("no producer", vec![], None, vec![], true),
            (
                "every claim listed",
                vec![producer("alice", k1, Some(bls)), producer("bob", k1, None)],
                Some(bls),
                vec![k1, bls],
                true,
            ),
            (
                "claims that name no code",
                vec![
                    producer("alice", NONE, Some(NONE)),
                    producer("bob", k1, None),
                ],
                Some(NONE),
                vec![k1],
                true,
            ),
            (
                "a producer's auth names code the list lacks",
                vec![producer("alice", k1, None), producer("bob", unlisted, None)],
                None,
                vec![k1, unlisted],
                false,
            ),
            (
                "a producer's finality names code the list lacks",
                vec![producer("alice", k1, Some(unlisted))],
                None,
                vec![k1, unlisted],
                false,
            ),
            (
                "aggregateFinality names code the list lacks",
                vec![producer("alice", k1, Some(bls))],
                Some(unlisted),
                vec![k1, bls, unlisted],
                false,
            ),
            (
                "a claim names the code of an entry of another vmType",
                vec![producer("alice", other_vm, None)],
                None,
                vec![other_vm],
                false,
            ),
            (
                "a claim shares its first 31 bytes with an entry's hash",
                vec![producer("alice", sharing(&k1, 31), None)],
                None,
                vec![sharing(&k1, 31)],
                false,
            ),
            // A hash that begins with eight zero bytes is a claim's code
            // as any other: named, and held to the list.
            (
                "claims name listed code whose hash begins with eight zero bytes",
                vec![producer("alice", lead0, Some(lead0))],
                Some(lead0),
                vec![lead0],
                true,
            ),
            (
                "a claim names code the list lacks whose hash begins with eight zero bytes",
                vec![
                    producer("alice", k1, None),
                    producer("bob", lead0_unlisted, None),
                ],
                None,
                vec![k1, lead0_unlisted],
                false,
            ),
        ];
        for (what, producers, aggregate, named, holds) in cases {
            for bft in [false, true] {
                let data = if bft {
                    ConsensusData::BftConsensus(BftConsensus {
                        producers: producers.clone(),
                    })
                } else {
                    ConsensusData::CftConsensus(CftConsensus {
                        producers: producers.clone(),
                    })
                };
                let record = Consensus {
                    data,
                    services: services.clone(),
                    aggregateFinality: aggregate,
                    ..Consensus::default()
                };
                assert_eq!(record.claimed_code(), named, "{what} (bft: {bft})");
                assert_eq!(record.claims_are_listed(), holds, "{what} (bft: {bft})");
            }
        }

        // The list asked is the record's own: with no entry, any claim
        // that names code breaks the rule
        let record = Consensus {
            data: ConsensusData::CftConsensus(CftConsensus {
                producers: vec![producer("alice", k1, None)],
            }),
            ..Consensus::default()
        };
        assert!(!record.claims_are_listed());
    }

    /// THE CLAIMS RULE IS ANSWERED FOR A LONG RECORD WITHIN SECONDS. A node
    /// asks the rule of a record a peer sent before it has checked any
    /// signature (the `newConsensus` of a light header), and no rule of
    /// the node bounds how many producers a record has: the size of a
    /// peer's message does. So a record of 100,000 producers, each with
    /// two claims that name code of their own, every one of the 200,000
    /// listed, is answered in far less than the bound here.
    ///
    /// THE FAULT IT CATCHES: each hash looked for by a walk over the
    /// hashes named before it, and then by a walk over the list. That is
    /// 4 * 10^10 comparisons of 32 bytes for one question, minutes of a
    /// node's time for a message nobody signed. (The questions are asked
    /// on a thread of their own, so that the test ends at its bound
    /// where the answer does not come.)
    #[test]
    fn the_claims_rule_is_answered_for_a_long_record_within_seconds() {
        const PRODUCERS: u32 = 100_000;
        const BOUND: std::time::Duration = std::time::Duration::from_secs(30);
        // (the number in the last bytes: two hashes differ only there)
        let hash = |n: u32| -> Checksum256 {
            let mut hash = [0x5a; 32];
            hash[28..].copy_from_slice(&n.to_be_bytes());
            hash.into()
        };
        let producers: Vec<Producer> = (0..PRODUCERS)
            .map(|i| Producer {
                name: AccountNumber::from(u64::from(i) + 1),
                auth: claim(hash(2 * i)),
                finality: Some(claim(hash(2 * i + 1))),
            })
            .collect();
        // The list holds the code of each claim, in the other order.
        let services: Vec<BlockHeaderAuthAccount> = (0..2 * PRODUCERS)
            .rev()
            .map(|n| BlockHeaderAuthAccount {
                codeNum: AccountNumber::from(u64::from(n) + 1),
                codeHash: hash(n),
                vmType: 0,
                vmVersion: 0,
            })
            .collect();
        let mut record = Consensus {
            data: ConsensusData::BftConsensus(BftConsensus { producers }),
            services,
            ..Consensus::default()
        };
        let unlisted = hash(2 * PRODUCERS);

        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let all_listed = record.claims_are_listed();
            // one more claim, the record's last, of code the list lacks
            record.aggregateFinality = Some(unlisted);
            let one_unlisted = record.claims_are_listed();
            let _ = answer.send((all_listed, one_unlisted, record.claimed_code()));
        });
        let (all_listed, one_unlisted, named) = answered.recv_timeout(BOUND).unwrap_or_else(|_| {
            panic!("no answer in {BOUND:?} for a record of {PRODUCERS} producers")
        });
        assert!(all_listed);
        assert!(!one_unlisted);
        // each hash once, in the order of the record
        assert_eq!(named.len(), 2 * PRODUCERS as usize + 1);
        assert_eq!(
            (named[0], named[1], named[named.len() - 1]),
            (hash(0), hash(1), unlisted)
        );
    }
}

#[cfg(test)]
mod replay_protection_tests {
    use super::*;
    use std::str::FromStr;

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_str(name).unwrap()
    }

    #[test]
    fn hash_mode_expires_eight_seconds_after_the_head() {
        let head = TimePointSec::from_ticks(1_800_000_000);
        let tapos = Tapos::hash(head, 5);
        assert_eq!(tapos.expiration, TimePointSec::from_ticks(1_800_000_008));
        assert_eq!(
            (tapos.flags, tapos.refBlockIndex, tapos.claimBudget),
            (0, 5, 0)
        );
        assert!(!tapos.is_sequenced());
        assert_eq!(
            tapos.replay_protection(),
            ReplayProtection::Hash {
                expiration: TimePointSec::from_ticks(1_800_000_008)
            }
        );
        // Inside the chain's window for the next block and the one after:
        // after the block's time, at most HASH_WINDOW_SECONDS after it.
        for block_time in [head.ticks() + 1, head.ticks() + 2] {
            assert!(block_time < tapos.expiration.ticks());
            assert!(tapos.expiration.ticks() <= block_time + Tapos::HASH_WINDOW_SECONDS);
        }
        assert!(Tapos::HASH_SIGN_AHEAD_SECONDS < Tapos::HASH_WINDOW_SECONDS);
    }

    #[test]
    fn sequenced_mode_carries_the_sequence_and_the_flag() {
        let tapos = Tapos::sequenced(1_800_000_000, 127);
        assert!(tapos.is_sequenced());
        assert_eq!(tapos.flags, Tapos::SEQUENCED_FLAG);
        assert_eq!(tapos.flags & !Tapos::VALID_FLAGS, 0);
        assert_eq!(
            tapos.replay_protection(),
            ReplayProtection::Sequenced {
                sequence: 1_800_000_000
            }
        );
        assert_eq!((tapos.refBlockIndex, tapos.claimBudget), (127, 0));
        // The layout is the one a time has: the same 8 bytes.
        assert_eq!(
            psio::to_pssz(&tapos.expiration),
            psio::to_pssz(&TimePointSec::from_ticks(1_800_000_000))
        );
    }

    #[test]
    fn a_sequence_is_the_head_time_or_one_above_the_last() {
        let (alice, bob) = (account("alice"), account("bob"));
        let head = TimePointSec::from_ticks(1_800_000_000);
        let mut memory = SequenceMemory::new();
        // The first is the head's time
        assert_eq!(memory.next(alice, head), 1_800_000_000);
        // A burst for one account under one head: each one above the last
        let burst: Vec<u32> = (0..5).map(|_| memory.next(alice, head)).collect();
        assert_eq!(
            burst,
            [
                1_800_000_001,
                1_800_000_002,
                1_800_000_003,
                1_800_000_004,
                1_800_000_005
            ]
        );
        // Another account has its own
        assert_eq!(memory.next(bob, head), 1_800_000_000);
        // The head moved, but not past what was signed: still one above
        assert_eq!(
            memory.next(alice, TimePointSec::from_ticks(1_800_000_003)),
            1_800_000_006
        );
        // The head moved past it: the head's time
        assert_eq!(
            memory.next(alice, TimePointSec::from_ticks(1_800_000_100)),
            1_800_000_100
        );
        // A head that went back (another node, a fork) never lowers it
        assert_eq!(
            memory.next(alice, TimePointSec::from_ticks(1_700_000_000)),
            1_800_000_101
        );
        // Never 0: the chain accepts no sequence that is not above 0
        assert_eq!(
            SequenceMemory::new().next(alice, TimePointSec::from_ticks(0)),
            1
        );
    }

    #[test]
    fn a_kept_memory_gives_the_heads_time_or_one_above_the_last_signed() {
        let next = Tapos::sequence_after_kept;
        assert_eq!(next(1_800_000_000, None), 1_800_000_000);
        assert_eq!(next(1_800_000_000, Some(0)), 1_800_000_000);
        assert_eq!(next(1_800_000_000, Some(1_799_999_990)), 1_800_000_000);
        // A burst within one second of the head runs ahead of it.
        assert_eq!(next(1_800_000_000, Some(1_800_000_000)), 1_800_000_001);
        assert_eq!(next(1_800_000_000, Some(1_800_000_007)), 1_800_000_008);
        // Up to what the chain could hold.
        assert_eq!(next(1_800_000_000, Some(1_800_003_600)), 1_800_003_601);
        // Never 0: the chain accepts no sequence that is not above 0.
        assert_eq!(next(0, None), 1);
        assert_eq!(next(-5, None), 1);
    }

    /// THE FAULT: a memory of another chain at this address, whose clock
    /// was ahead, believed: every sequence signed from it is more than the
    /// chain allows above the block's time, and each is refused.
    #[test]
    fn a_kept_memory_the_chain_could_not_hold_is_dropped() {
        let next = Tapos::sequence_after_kept;
        assert_eq!(next(1_800_000_000, Some(1_800_003_601)), 1_800_000_000);
        assert_eq!(next(1_800_000_000, Some(u32::MAX)), 1_800_000_000);
        // A process's memory is not kept, and is not dropped: a head that
        // went back never lowers it (`a_sequence_is_the_head_time_or_one_above_the_last`).
        assert_eq!(
            Tapos::sequence_after(1_800_000_000, 1_800_003_601),
            1_800_003_602
        );
    }

    #[test]
    fn the_nodes_three_refusals_for_a_used_sequence_are_known() {
        const NAMED: &str = "transaction sequence 1800000000 is not above the last of alice, 1800000009: this or a later transaction of the account was applied";
        const SAME: &str =
            "This transaction, or another of its account with the same sequence, was applied.";
        const LATER: &str = "A later transaction of this account was applied; sign it again.";
        assert!([NAMED, SAME, LATER].into_iter().all(is_sequence_refusal));
        // The account's last, where the words name it; 0 where they do not.
        assert_eq!(
            [NAMED, SAME, LATER].map(refused_sequence_last),
            [Some(1_800_000_009), Some(0), Some(0)]
        );
        const ABOVE: &str = "transaction sequence 6 is not above the last of alice, 4294967301: this or a later transaction of the account was applied";
        assert_eq!(refused_sequence_last(ABOVE), Some(0));
        // Not these: nothing is signed again for them.
        for other in [
            "transaction has expired",
            "transaction's reference block is more than 120 blocks old",
            "Insufficient token balance",
            "transaction sequence is more than 3600 above the block's time in seconds",
        ] {
            assert!(!is_sequence_refusal(other), "{other}");
            assert_eq!(refused_sequence_last(other), None, "{other}");
        }
    }

    #[test]
    fn the_process_memory_gives_a_burst_distinct_rising_sequences() {
        let account = account("seqburst");
        let head = TimePointSec::from_ticks(1_800_000_000);
        let got: Vec<u32> = (0..4).map(|_| next_sequence(account, head)).collect();
        assert_eq!(
            got,
            [1_800_000_000, 1_800_000_001, 1_800_000_002, 1_800_000_003]
        );
    }

    #[test]
    fn a_sequence_by_height_is_the_heights_first_number_or_one_above_the_last() {
        let next = Tapos::sequence_at_height;
        assert_eq!(Tapos::SEQUENCES_PER_BLOCK, 1024);
        assert_eq!(next(5, 0), 5_120);
        assert_eq!(next(5, 5_000), 5_120);
        assert_eq!(next(5, 5_119), 5_120);
        assert_eq!(next(5, 5_120), 5_121);
        assert_eq!(next(5, 9_000), 9_001);
        assert_eq!(next(0, 0), 1);
        assert_eq!(next(4_194_304, 0), 1 << 32);
        assert_eq!(next(u32::MAX, 0), 4_398_046_510_080);
        assert_eq!(next(5, u64::MAX), u64::MAX);
    }

    #[test]
    fn a_kept_number_by_height_is_believed_up_to_the_widest_window() {
        let next = Tapos::sequence_at_height_kept;
        assert_eq!(Tapos::MAX_SEQUENCE_WINDOW_BLOCKS, 1_048_576);
        assert_eq!(next(5, None), 5_120);
        assert_eq!(next(5, Some(0)), 5_120);
        assert_eq!(next(5, Some(7_000)), 7_001);
        assert_eq!(next(0, None), 1);
        let most = (5 + 1_048_576) * 1024;
        assert_eq!(next(5, Some(most)), most + 1);
        assert_eq!(next(5, Some(most + 1)), 5_120);
        assert_eq!(next(5, Some(u64::MAX)), 5_120);
        assert_eq!(Tapos::sequence_at_height(5, most + 1), most + 2);
    }

    #[test]
    fn the_header_of_a_sequence_by_height_holds_its_low_32_bits() {
        let whole = (1u64 << 32) + 5;
        let tapos = Tapos::sequenced_at_height(whole, 127);
        assert!(tapos.is_sequenced());
        assert_eq!(tapos.flags, Tapos::SEQUENCED_FLAG);
        assert_eq!(
            tapos.replay_protection(),
            ReplayProtection::Sequenced { sequence: 5 }
        );
        assert_eq!((tapos.refBlockIndex, tapos.claimBudget), (127, 0));
        assert_eq!(
            Tapos::sequenced_at_height(4_294_967_295, 3)
                .expiration
                .ticks(),
            4_294_967_295
        );
        assert_eq!(Tapos::sequenced_at_height(1 << 32, 3).expiration.ticks(), 0);
        assert_eq!(
            Tapos::sequenced_at_height(5_120, 3),
            Tapos::sequenced(5_120, 3)
        );
    }

    #[test]
    fn a_memory_by_height_gives_a_burst_rising_numbers_and_a_later_block_its_first() {
        let (alice, bob) = (account("alice"), account("bob"));
        let mut memory = HeightSequenceMemory::new();
        assert_eq!(memory.next(alice, 7), 7_168);
        assert_eq!(memory.next(alice, 7), 7_169);
        assert_eq!(memory.next(alice, 7), 7_170);
        assert_eq!(memory.next(bob, 7), 7_168);
        assert_eq!(memory.next(alice, 8), 8_192);
        assert_eq!(memory.next(alice, 6), 8_193);
        assert_eq!(HeightSequenceMemory::new().next(alice, 0), 1);
    }

    #[test]
    fn a_memory_by_height_is_raised_to_the_chains_last_and_never_lowered() {
        let (alice, bob) = (account("alice"), account("bob"));
        let mut memory = HeightSequenceMemory::new();
        assert_eq!(memory.next(alice, 7), 7_168);
        memory.raise(alice, (1 << 32) + 9);
        assert_eq!(memory.next(alice, 7), (1 << 32) + 10);
        memory.raise(alice, 100);
        assert_eq!(memory.next(alice, 7), (1 << 32) + 11);
        memory.raise(bob, 9_000);
        assert_eq!(memory.next(bob, 7), 9_001);
    }

    #[test]
    fn a_memory_by_height_forgets_one_account() {
        let (alice, bob) = (account("alice"), account("bob"));
        let mut memory = HeightSequenceMemory::new();
        memory.raise(alice, 1 << 40);
        memory.raise(bob, 1 << 40);
        memory.forget(alice);
        assert_eq!(memory.next(alice, 7), 7_168);
        assert_eq!(memory.next(bob, 7), (1 << 40) + 1);
    }

    #[test]
    fn the_process_memory_by_height_gives_raises_and_forgets_and_is_its_own() {
        let account = account("seqheight");
        assert_eq!(next_sequence_at_height(account, 7), 7_168);
        assert_eq!(next_sequence_at_height(account, 7), 7_169);
        raise_sequence_at_height(account, (1 << 32) + 9);
        assert_eq!(next_sequence_at_height(account, 7), (1 << 32) + 10);
        forget_sequence_at_height(account);
        assert_eq!(next_sequence_at_height(account, 9), 9_216);
        assert_eq!(
            next_sequence(account, TimePointSec::from_ticks(1_800_000_000)),
            1_800_000_000
        );
        assert_eq!(next_sequence_at_height(account, 9), 9_217);
    }

    #[test]
    fn a_refusals_last_above_32_bits_is_read_whole() {
        const ABOVE: &str = "transaction sequence 6 is not above the last of alice, 4294967301: this or a later transaction of the account was applied";
        const BELOW: &str = "transaction sequence 1800000000 is not above the last of alice, 1800000009: this or a later transaction of the account was applied";
        const SAME: &str =
            "This transaction, or another of its account with the same sequence, was applied.";
        const LATER: &str = "A later transaction of this account was applied; sign it again.";
        assert_eq!(
            [ABOVE, BELOW, SAME, LATER].map(refused_sequence_last_whole),
            [Some(4_294_967_301), Some(1_800_000_009), Some(0), Some(0)]
        );
        for other in [
            "transaction has expired",
            "transaction sequence is more than 3600 above the block's time in seconds",
            "transaction sequence 7168 is outside the window of block 9",
        ] {
            assert_eq!(refused_sequence_last_whole(other), None, "{other}");
        }
    }

    #[test]
    fn the_window_refusal_is_told_from_every_other() {
        const WINDOW: &str = "transaction sequence 7168 is outside the window of block 9";
        assert!(is_sequence_window_refusal(WINDOW));
        assert!(!is_sequence_refusal(WINDOW));
        for other in [
            "transaction sequence 6 is not above the last of alice, 4294967301: this or a later transaction of the account was applied",
            "This transaction, or another of its account with the same sequence, was applied.",
            "A later transaction of this account was applied; sign it again.",
            "transaction sequence is more than 3600 above the block's time in seconds",
            "transaction has expired",
            "",
        ] {
            assert!(!is_sequence_window_refusal(other), "{other}");
        }
    }
}
