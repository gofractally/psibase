#![allow(non_snake_case)]

use crate::{AccountNumber, MethodNumber, TimePointSec, TimePointUSec, VMOptions};
use async_graphql::{InputObject, SimpleObject, Union};

// TODO: move
/// A SHA-256 digest: 32 bytes, hex in JSON (C++ `psibase::Checksum256`).
pub type Checksum256 = [u8; 32];

pub type BlockNum = u32;
pub type BlockTime = TimePointUSec;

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
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::Key, psio::JsonText, psio::Serde)]
pub struct GenesisActionData {
    pub memo: String,
    pub services: Vec<GenesisService>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::Key, psio::JsonText, psio::Serde)]
pub struct GenesisService {
    pub service: AccountNumber,
    pub flags: u64,
    pub vmType: u8,
    pub vmVersion: u8,
    pub code: Vec<u8>,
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
#[graphql(input_name = "ClaimInput")]
#[graphql(complex)]
pub struct Claim {
    pub service: AccountNumber,
    #[graphql(skip_output)]
    pub rawData: Vec<u8>,
}

/// In GraphQL the bytes are hex text, as in JSON.
#[async_graphql::ComplexObject]
impl Claim {
    #[allow(non_snake_case)]
    async fn rawData(&self) -> String {
        psio::to_hex(&self.rawData)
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

/// Rules for TAPOS:
/// * Reference block's number must be either:
///    * One of the most-recent 128 blocks. For this case, refBlockIndex = blockNum & 0x7f
///    * A multiple of 8192. For this case, refBlockIndex = (blockNum >> 13) | 0x80
/// * refBlockSuffix = last 4 bytes of the block ID, bit-casted to u32     .
///
/// Transact maintains block suffixes for:
/// * The most-recent 128 blocks. This allows transactions to depend on other recent transactions.
/// * The most-recent 128 blocks which have block numbers which are a multiple of 8192. This gives
///   users which sign transactions offline plenty of time to do so.
///
/// If the blocks are all 1 second apart, then the second case allows up to 12 days to sign and execute
/// a transaction. If the blocks have variable length, then the amount of available time will vary with
/// network activity. If we assume a max sustained block rate of 4 per sec, then this still allows 3 days.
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
    pub refBlockSuffix: u32,
    pub flags: u16,
    pub refBlockIndex: u8,
}

impl Tapos {
    pub const DO_NOT_BROADCAST_FLAG: u16 = 1 << 0;
    /// The transaction is sequenced (gofractally/psibase#2512): its
    /// `expiration` is not a time but a sequence number of the account that
    /// sends its first action. No code may read `expiration` without
    /// looking at this flag.
    pub const SEQUENCED_FLAG: u16 = 1 << 1;
    pub const VALID_FLAGS: u16 = 0x0003;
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

#[derive(Debug, Clone, PartialEq, Eq, Union, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
/// default `WasmConfigRow` holds the chain's default limits. The encoding
/// does not depend on defaults (PSSZ prunes only absent trailing optionals),
/// so the two are the same bytes for the same values.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Consensus {
    pub data: ConsensusData,
    pub services: Vec<BlockHeaderAuthAccount>,
    pub wasmConfig: BlockHeaderWasmConfig,
    /// How a block's finality is proved (C++ `Consensus::aggregateFinality`,
    /// gofractally/psibase#2399). Absent: one signature of each producer
    /// that committed. Set: one signature, the sum of the signatures of the
    /// producers a bitmap names, checked by this verify service. Whatever
    /// makes a `Consensus` from another one carries it over. A trailing
    /// optional: a consensus without it has the bytes and the hash it had
    /// before the member existed.
    pub aggregateFinality: Option<AccountNumber>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct PendingConsensus {
    pub consensus: Consensus,
    pub blockNum: BlockNum,
}

/// This commits to all the state used to verify block signatures.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct BlockHeader {
    pub previous: Checksum256,
    pub blockNum: BlockNum,
    pub time: BlockTime,
    pub producer: AccountNumber,
    pub term: TermNum,
    pub commitNum: BlockNum,

    // Holds a sha256 of the current JointConsensus
    pub consensusState: Checksum256,

    // The hash of the transactions in the block: of two hashes, one of
    // what a node needs of the block's body to compute the state (the
    // transactions and the subjective data recorded for them) and one of
    // the proofs (doc/consensus/block-sections.md, [`crate::BlockHashes`]).
    // It does not depend on execution, so it can be verified early. It is
    // where `trxMerkleRoot` was and as long: a reader that knows the
    // header as it was (a service compiled then) reads every member it
    // knows.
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
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
pub fn delta_commit_hash(set: &Checksum256, producer: AccountNumber, through: BlockNum) -> Checksum256 {
    let mut bytes = [0u8; 44];
    bytes[..32].copy_from_slice(set);
    bytes[32..40].copy_from_slice(&producer.value.to_le_bytes());
    bytes[40..].copy_from_slice(&through.to_le_bytes());
    crate::sha256(&bytes)
}

/// The bytes a [`DeltaCommit`]'s `proof` signs: the 16 bytes
/// `psibase.dcommit\0`, then producer (8 bytes), through (4 bytes), both
/// little-endian, and commit (32 bytes): 60 bytes. The first 16 keep the
/// signature from being one of anything else the key signs.
pub fn delta_commit_signed(producer: AccountNumber, through: BlockNum, commit: &Checksum256) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(60);
    bytes.extend_from_slice(b"psibase.dcommit\0");
    bytes.extend_from_slice(&producer.value.to_le_bytes());
    bytes.extend_from_slice(&through.to_le_bytes());
    bytes.extend_from_slice(commit);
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
/// header's `trxHash` is over the hash of the first two sections and
/// `proofHash`, so a block without its proofs is verified against its
/// header as a block with them is.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    /// it through the execution hash
    /// (doc/consensus/header-v2.md, section 10).
    pub failedEvents: Option<Vec<u8>>,
    /// The commits to delta sets this block includes
    /// (doc/consensus/delta-set-attestation.md, C2), in the order the
    /// block applies them. Present exactly when the block includes one.
    /// The header's `trxHash` covers the section through the execution
    /// hash, after the record of failed events.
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
        self.subjectiveData.push(trx.subjectiveData.unwrap_or_default());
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

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct SignedBlock {
    pub block: Block,
    pub signature: Vec<u8>,
    /// Additional signatures, where the consensus algorithm requires them.
    pub auxConsensusData: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct BlockInfo {
    pub header: BlockHeader,
    pub blockId: Checksum256,
}

/// The key form of a [`Claim`] (C++ `psibase::ClaimKey`).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::Key, psio::JsonText, psio::Serde)]
pub struct ClaimKey {
    pub service: AccountNumber,
    pub rawData: Vec<u8>,
}
